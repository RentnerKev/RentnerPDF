//! The XML of an electronic invoice that a PDF contains.

use crate::hash::FxHashSet;
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, ObjRef, Object, Stream};
use crate::pdf::syntax::{Meter, decode_content, decode_text};

use super::{Document, Error};

/// The names that Factur-X, ZUGFeRD and Order-X give their file.
const FILE_NAMES: [&str; 4] = [
    "factur-x.xml",
    "xrechnung.xml",
    "zugferd-invoice.xml",
    "order-x.xml",
];
/// How the root of an invoice starts in every version of ZUGFeRD.
const ROOT_NAME: &[u8] = b"CrossIndustry";
const MAX_WORK: u64 = 64 * 1024 * 1024;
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

impl Document {
    /// Return the embedded XML of a Factur-X or ZUGFeRD invoice.
    ///
    /// A file with one of the standard names wins. Without one, this is the
    /// first XML file that looks like such an invoice.
    pub fn invoice(&self) -> Result<Option<InvoiceFile>, Error> {
        let index = self.indexed.xref();
        let catalog = index.get::<Dict>(index.root()).ok_or(Error::InvalidPdf)?;
        let mut files = Files {
            document: self,
            meter: Meter::new(MAX_WORK),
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
}

struct Files<'a> {
    document: &'a Document,
    meter: Meter,
    visited: FxHashSet<ObjRef>,
    found: Vec<(String, Stream)>,
}

impl Files<'_> {
    fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        self.meter
            .charge_bytes(bytes.max(1), 1)
            .map_err(|_| Error::Limit)
    }

    /// The object of an entry, unless it was already there.
    fn resolve(&mut self, entry: MaybeRef<Object>) -> Option<Object> {
        match entry {
            MaybeRef::Ref(reference) => self
                .visited
                .insert(reference)
                .then(|| self.document.indexed.xref().get(reference))?,
            MaybeRef::NotRef(object) => Some(object),
        }
    }

    fn tree(&mut self, node: &Dict, depth: usize) -> Result<(), Error> {
        if depth >= MAX_DEPTH {
            return Err(Error::Limit);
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

    fn add(&mut self, entry: MaybeRef<Object>) -> Result<(), Error> {
        let Some(Object::Dict(specification)) = self.resolve(entry) else {
            return Ok(());
        };
        self.charge(specification.data().len())?;
        if self.found.len() >= MAX_FILES {
            return Err(Error::Limit);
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

    fn invoice(mut self) -> Result<Option<InvoiceFile>, Error> {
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

    fn decode(&mut self, file: &Stream) -> Result<Option<Vec<u8>>, Error> {
        decode_content(file, &mut self.meter, &self.document.parse).map_err(|_| Error::Limit)
    }
}

/// The name with its length in front, then the XML. Nothing without a file.
#[cfg(all(target_arch = "wasm32", not(rentnerpdf_layout_viewer)))]
pub(in crate::viewer) fn encode(file: Option<InvoiceFile>) -> Vec<u8> {
    let Some(InvoiceFile { name, xml }) = file else {
        return Vec::new();
    };
    let mut output = Vec::with_capacity(4 + name.len() + xml.len());
    output.extend_from_slice(&(name.len() as u32).to_le_bytes());
    output.extend_from_slice(name.as_bytes());
    output.extend_from_slice(&xml);
    output
}
