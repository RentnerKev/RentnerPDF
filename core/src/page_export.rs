//! Exports pages of existing PDFs as a new document: a selection of one
//! document in any order, each page turned if asked for (#313), or several
//! documents one after the other (#318).
//!
//! The pages keep their encoded content, fonts and images, so text stays
//! selectable and vector graphics stay vectors. With the pages come their
//! annotations, the form fields on them, the bookmarks that lead to them and
//! the layers they use. Everything else of the source stays behind: see
//! `docs/usage.md`, "Export pages of a PDF" and "Merge PDFs".
//!
//! The sources are untrusted. Reading and copying them counts against
//! [`Limits::max_letterhead_parse_bytes`](crate::Limits), like a letterhead.

mod annotations;
mod copy;
mod destinations;
mod document;
mod form_share;
mod forms;
mod layers;
mod merge;
mod outline;
mod resources;
mod selection;

pub use merge::PdfMerge;
pub use selection::PageSelection;

use crate::cancel::CancelToken;
use crate::engine::Engine;
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;
use crate::pdf::syntax::{self, LoadPdfError, MAX_PREDICTOR_ROW, ParseWork, Pdf, Refusal};

use copy::{Copier, Shared, Stop};

/// What [`Engine::export_pages`] exports: a PDF file and the pages to take
/// from it, in the order of the new document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageExport {
    source: Vec<u8>,
    pages: Vec<PageSelection>,
    cancel: CancelToken,
}

impl PageExport {
    /// Exports `pages` of the PDF file `source`.
    #[must_use]
    pub fn new(source: Vec<u8>, pages: Vec<PageSelection>) -> Self {
        Self {
            source,
            pages,
            cancel: CancelToken::new(),
        }
    }

    /// Cancels the export when `token` is cancelled: it stops at the next
    /// object with [`ErrorCode::Aborted`].
    #[must_use]
    pub fn with_cancel(mut self, token: CancelToken) -> Self {
        self.cancel = token;
        self
    }
}

impl Engine {
    /// Writes a new PDF with the selected pages of an existing one, in the
    /// order of the selection.
    ///
    /// The same file and selection always produce the same bytes. The engine's
    /// fonts are not used.
    ///
    /// ```
    /// use rentnerpdf::{Engine, EngineOptions, PageExport, PageSelection, RenderInput};
    ///
    /// let engine = Engine::new(EngineOptions::default())?;
    /// let source = engine.render(br#"{"v":1,"pages":[{},{},{}]}"#)?;
    /// let pages = vec![PageSelection::page(2).rotated(90), PageSelection::page(0)];
    /// let pdf = engine.export_pages(PageExport::new(source, pages))?;
    /// assert!(pdf.starts_with(b"%PDF-"));
    /// # Ok::<(), rentnerpdf::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`ErrorCode::InvalidPageSelection`] for an empty selection, a page the
    /// document does not have or a page selected twice,
    /// [`ErrorCode::UnsupportedPdf`] for a file that is damaged, encrypted or
    /// no PDF, [`ErrorCode::LimitExceeded`] beyond the engine's limits and
    /// [`ErrorCode::Aborted`] for a cancelled export.
    pub fn export_pages(&self, export: PageExport) -> Result<Vec<u8>, Error> {
        let PageExport {
            source,
            pages,
            cancel,
        } = export;
        let _active = self.begin();
        let limits = self.limits();
        cancel.check()?;
        check_size(source.len(), limits)?;
        let budget = limits.max_letterhead_parse_bytes;
        let shared = Shared::new(budget, &cancel);
        let (pdf, parse) = open(source, &shared).map_err(|stop| stop.into_error(budget))?;
        let pages = selection::expand(&pages, pdf.pages().len(), limits.max_pages, 0)?;
        let pages: Vec<_> = pages.iter().map(|page| page.of(0)).collect();
        let mut copiers = [Copier::new(&pdf, &parse, &shared)];
        document::write(&mut copiers, &pages, &shared, &mut 0)
            .map_err(|stop| stop.into_error(budget))
    }
}

/// Reads a source document.
fn open(source: Vec<u8>, shared: &Shared<'_>) -> copy::Result<(Pdf, ParseWork)> {
    let invalid = unreadable(&source);
    let parse = syntax::parse_work(&source, shared.left())?;
    shared.charge(parse.bytes)?;
    let pdf = Pdf::new(source).map_err(|error| match error {
        LoadPdfError::Encrypted => Stop::Refused(Refusal::Encrypted),
        LoadPdfError::Invalid => Stop::Failed(unsupported(invalid)),
    })?;
    Ok((pdf, parse))
}

/// What to say about a source that cannot be read. Files without the header
/// can still be read, so this only picks the message for those that cannot.
pub(crate) fn unreadable(source: &[u8]) -> &'static str {
    if source.starts_with(b"%PDF-") {
        "the PDF is damaged and cannot be read"
    } else {
        "the file is not a PDF"
    }
}

/// Checks the size of the sources before a binding copies them.
pub(crate) fn check_size(bytes: usize, limits: &Limits) -> Result<(), Error> {
    if bytes > limits.max_asset_bytes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "the PDF has {bytes} bytes, the limit is {} (maxAssetBytes)",
                limits.max_asset_bytes
            ),
        ));
    }
    Ok(())
}

pub(crate) fn unsupported(message: &str) -> Error {
    Error::new(ErrorCode::UnsupportedPdf, message)
}

impl Stop {
    fn into_error(self, budget: u64) -> Error {
        match self {
            Self::Refused(refusal) => refused(refusal, budget),
            Self::Failed(error) => error,
        }
    }
}

pub(crate) fn refused(refusal: Refusal, budget: u64) -> Error {
    let message = match refusal {
        Refusal::Encrypted => {
            return Error::encrypted_pdf(
                "the PDF is encrypted: pages of protected documents are not exported",
            );
        }
        Refusal::DirectStream => {
            return unsupported("the PDF contains a stream outside of an indirect object");
        }
        Refusal::Budget => format!(
            "reading and copying the PDF takes more work than the limit of {budget} bytes (maxLetterheadParseBytes)"
        ),
        Refusal::Predictor => format!(
            "a stream of the PDF has invalid predictor dimensions or rows beyond {MAX_PREDICTOR_ROW} bytes"
        ),
        Refusal::Structure(reason) => format!("the PDF exceeds a structural limit: {reason}"),
    };
    Error::new(ErrorCode::LimitExceeded, message)
}
