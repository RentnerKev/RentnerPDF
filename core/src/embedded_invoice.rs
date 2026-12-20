//! The XML of an electronic invoice that a PDF contains: the one search that
//! the viewer (#320) and the engine (#375) share.
//!
//! The source is untrusted. The search counts the bytes it reads and decodes
//! against a budget: the viewer's own, or the engine's
//! [`Limits::max_letterhead_parse_bytes`](crate::Limits) like a page export.

use std::sync::Arc;

use crate::cancel::CancelToken;
use crate::engine::Engine;
use crate::error::{Error, ErrorCode};
use crate::hash::FxHashSet;
use crate::page_export;
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, ObjRef, Object, Stream};
use crate::pdf::syntax::{
    self, Index, LoadPdfError, Meter, ParseWork, Pdf, Refusal, decode_content, decode_text,
};

/// The names that Factur-X, ZUGFeRD and Order-X give their file.
const FILE_NAMES: [&str; 4] = [
    "factur-x.xml",
    "xrechnung.xml",
    "zugferd-invoice.xml",
    "order-x.xml",
];
/// How the root of an invoice starts in every version of ZUGFeRD.
const ROOT_NAME: &[u8] = b"CrossIndustry";
const MAX_FILES: usize = 4096;
const MAX_NAME_BYTES: usize = 1024;
const MAX_DEPTH: usize = 32;

/// The file with the data of an electronic invoice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceFile {
    /// Its name in the PDF.
    pub name: String,
    /// Its bytes. Empty if the PDF does not have them in a readable form.
    pub xml: Vec<u8>,
}

/// What [`Engine::invoice_file`] searches: a PDF file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceSearch {
    source: Vec<u8>,
    cancel: CancelToken,
}

impl InvoiceSearch {
    /// Searches the PDF file `source`.
    #[must_use]
    pub fn new(source: Vec<u8>) -> Self {
        Self {
            source,
            cancel: CancelToken::new(),
        }
    }

    /// Cancels the search when `token` is cancelled: it stops at the next
    /// file with [`ErrorCode::Aborted`].
    #[must_use]
    pub fn with_cancel(mut self, token: CancelToken) -> Self {
        self.cancel = token;
        self
    }
}

impl Engine {
    /// Returns the embedded XML of a Factur-X or ZUGFeRD invoice, with the
    /// name and the bytes that the PDF has. `None` without one.
    ///
    /// A file with one of the standard names wins. Without one, this is the
    /// first XML file that looks like such an invoice. The XML is not
    /// checked.
    ///
    /// ```
    /// use rentnerpdf::{Engine, EngineOptions, InvoiceSearch};
    ///
    /// let engine = Engine::new(EngineOptions::default())?;
    /// let pdf = engine.render(br#"{"v":1,"pages":[{}]}"#)?;
    /// assert_eq!(engine.invoice_file(InvoiceSearch::new(pdf))?, None);
    /// # Ok::<(), rentnerpdf::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`ErrorCode::UnsupportedPdf`] for a file that is damaged, encrypted or
    /// no PDF, [`ErrorCode::LimitExceeded`] beyond the engine's limits and
    /// [`ErrorCode::Aborted`] for a cancelled search.
    pub fn invoice_file(&self, search: InvoiceSearch) -> Result<Option<InvoiceFile>, Error> {
        let InvoiceSearch { source, cancel } = search;
        let _active = self.begin();
        let limits = self.limits();
        cancel.check()?;
        page_export::check_size(source.len(), limits)?;
        let budget = limits.max_letterhead_parse_bytes;
        let refused = |refusal| refused(refusal, budget);
        let damaged = page_export::unreadable(&source);
        let mut meter = Meter::new(budget);
        let parse = syntax::parse_work(&source, budget).map_err(refused)?;
        meter
            .charge(parse.bytes)
            .map_err(|_| refused(Refusal::Budget))?;
        let pdf = Pdf::new(source).map_err(|error| match error {
            LoadPdfError::Encrypted => refused(Refusal::Encrypted),
            LoadPdfError::Invalid => page_export::unsupported(damaged),
        })?;
        find(pdf.xref(), &parse, &mut meter, Some(&cancel)).map_err(|stop| match stop {
            Stop::Invalid => page_export::unsupported(damaged),
            Stop::Refused(refusal) => refused(refusal),
            Stop::Aborted(error) => error,
        })
    }
}

fn refused(refusal: Refusal, budget: u64) -> Error {
    match refusal {
        Refusal::Encrypted => page_export::unsupported(
            "the PDF is encrypted: the files of protected documents are not read",
        ),
        Refusal::Budget => Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "reading the files of the PDF takes more work than the limit of {budget} bytes (maxLetterheadParseBytes)"
            ),
        ),
        other => page_export::refused(other, budget),
    }
}

/// Why a search stopped.
#[derive(Debug)]
pub(crate) enum Stop {
    /// The document has no catalog.
    Invalid,
    /// The search costs more than the meter allows or meets a structure
    /// beyond its fixed bounds.
    Refused(Refusal),
    /// The token was cancelled.
    Aborted(Error),
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

/// The invoice of the document behind `index`: the files of its name tree,
/// then those the document associates with itself.
///
/// Every dictionary, array and decoded stream counts against `meter`; the
/// search stops with [`Stop::Aborted`] at the next dictionary or file once
/// `cancel` is cancelled.
pub(crate) fn find(
    index: &Arc<Index>,
    parse: &ParseWork,
    meter: &mut Meter,
    cancel: Option<&CancelToken>,
) -> Result<Option<InvoiceFile>, Stop> {
    let catalog = index.get::<Dict>(index.root()).ok_or(Stop::Invalid)?;
    let mut files = Files {
        index,
        parse,
        meter,
        cancel,
        visited: FxHashSet::default(),
        found: Vec::new(),
    };
    files.charge(catalog.data().len())?;
    if let Some(tree) = catalog
        .get::<Dict>(b"Names")
        .and_then(|names| names.get::<Dict>(b"EmbeddedFiles"))
    {
        files.tree(&tree, 0)?;
    }
    // Files that belong to the document, in case no name leads to them.
    if let Some(associated) = catalog.get::<Array>(b"AF") {
        files.charge(associated.data().len())?;
        for entry in associated.raw_iter() {
            files.add(entry)?;
        }
    }
    files.invoice()
}

struct Files<'a> {
    index: &'a Arc<Index>,
    parse: &'a ParseWork,
    meter: &'a mut Meter,
    cancel: Option<&'a CancelToken>,
    visited: FxHashSet<ObjRef>,
    found: Vec<(String, Stream)>,
}

impl Files<'_> {
    fn proceed(&self) -> Result<(), Stop> {
        self.cancel
            .map_or(Ok(()), CancelToken::check)
            .map_err(Stop::Aborted)
    }

    fn charge(&mut self, bytes: usize) -> Result<(), Stop> {
        self.proceed()?;
        Ok(self
            .meter
            .charge_bytes(bytes.max(1), 1)
            .map_err(Refusal::from)?)
    }

    /// The object of an entry, unless it was already there.
    fn resolve(&mut self, entry: MaybeRef<Object>) -> Option<Object> {
        match entry {
            MaybeRef::Ref(reference) => self
                .visited
                .insert(reference)
                .then(|| self.index.get(reference))?,
            MaybeRef::NotRef(object) => Some(object),
        }
    }

    fn tree(&mut self, node: &Dict, depth: usize) -> Result<(), Stop> {
        if depth >= MAX_DEPTH {
            return Err(
                Refusal::Structure("the name tree of its files is nested too deeply").into(),
            );
        }
        self.charge(node.data().len())?;
        if let Some(names) = node.get::<Array>(b"Names") {
            self.charge(names.data().len())?;
            for entry in names.raw_iter().skip(1).step_by(2) {
                self.add(entry)?;
            }
        }
        if let Some(children) = node.get::<Array>(b"Kids") {
            self.charge(children.data().len())?;
            for entry in children.raw_iter() {
                if let Some(Object::Dict(child)) = self.resolve(entry) {
                    self.tree(&child, depth + 1)?;
                }
            }
        }
        Ok(())
    }

    fn add(&mut self, entry: MaybeRef<Object>) -> Result<(), Stop> {
        let Some(Object::Dict(specification)) = self.resolve(entry) else {
            return Ok(());
        };
        self.charge(specification.data().len())?;
        if self.found.len() >= MAX_FILES {
            return Err(Refusal::Structure("it has too many embedded files").into());
        }
        let name = [b"UF".as_slice(), b"F"].into_iter().find_map(|key| {
            match specification.get::<Object>(key) {
                Some(Object::String(name)) if name.len() <= MAX_NAME_BYTES => {
                    Some(decode_text(&name))
                }
                _ => None,
            }
        });
        let file = specification
            .get::<Dict>(b"EF")
            .and_then(|files| files.get::<Stream>(b"UF").or_else(|| files.get(b"F")));
        if let (Some(name), Some(file)) = (name, file) {
            self.found.push((name, file));
        }
        Ok(())
    }

    fn invoice(mut self) -> Result<Option<InvoiceFile>, Stop> {
        let found = std::mem::take(&mut self.found);
        let standard = FILE_NAMES.iter().find_map(|expected| {
            found
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(expected))
        });
        if let Some((name, file)) = standard {
            let xml = self.decode(file)?.unwrap_or_default();
            return Ok(Some(InvoiceFile {
                name: name.clone(),
                xml,
            }));
        }
        for (name, file) in found {
            let is_xml = name
                .len()
                .checked_sub(4)
                .and_then(|start| name.get(start..))
                .is_some_and(|end| end.eq_ignore_ascii_case(".xml"));
            if is_xml
                && let Some(xml) = self.decode(&file)?
                && xml
                    .windows(ROOT_NAME.len())
                    .take(4096)
                    .any(|part| part == ROOT_NAME)
            {
                return Ok(Some(InvoiceFile { name, xml }));
            }
        }
        Ok(None)
    }

    fn decode(&mut self, file: &Stream) -> Result<Option<Vec<u8>>, Stop> {
        self.proceed()?;
        Ok(decode_content(file, self.meter, self.parse)?)
    }
}
