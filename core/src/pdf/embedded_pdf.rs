//! Drawing pages of other PDF documents.
//!
//! `Surface::draw_pdf_page` embeds a page as a form XObject. The page and everything it
//! needs are copied by [`PageImporter`](crate::pdf::import::PageImporter) when the document is
//! finished; a page that is drawn several times is copied once.

use std::collections::HashMap;
use std::fmt::{self, Debug, Display, Formatter};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::hash::Prehashed;
use crate::pdf::configure::{PdfVersion, ValidationError};
use crate::pdf::error::Error;
use crate::pdf::import::{ImportError, ImportPage, PageImporter};
use crate::pdf::serialize::Serializer;
use crate::pdf::surface::Location;
use crate::pdf::syntax::{Page, Pdf};
use crate::pdf::writer::{Chunk, Ref};

/// Why a page of another PDF cannot be embedded.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum PdfError {
    /// The page does not exist.
    InvalidPage(usize),
    /// A resource of the page contains invalid PDF data.
    InvalidResource,
    /// The embedded PDF has a newer version than the document being written; the argument is
    /// the version of the embedded PDF.
    VersionMismatch(PdfVersion),
}

impl Display for PdfError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPage(index) => write!(f, "invalid page index {index}"),
            Self::InvalidResource => f.write_str("invalid resource in an imported PDF page"),
            Self::VersionMismatch(version) => write!(
                f,
                "embedded PDF requires {}, which is newer than the selected PDF version",
                version.as_str()
            ),
        }
    }
}

impl std::error::Error for PdfError {}

impl From<ImportError> for PdfError {
    fn from(error: ImportError) -> Self {
        match error {
            ImportError::InvalidPage(index) => Self::InvalidPage(index),
            ImportError::InvalidResource => Self::InvalidResource,
        }
    }
}

struct Repr(Arc<Pdf>);

impl Debug for Repr {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("PdfDocument { .. }")
    }
}

impl Hash for Repr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.data().as_slice().hash(state);
    }
}

/// An external PDF document.
#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub struct PdfDocument(Arc<Prehashed<Repr>>);

impl PdfDocument {
    /// A document from a loaded PDF.
    pub fn new(pdf: Arc<Pdf>) -> Self {
        Self(Arc::new(Prehashed::new(Repr(pdf))))
    }

    pub(crate) fn pdf(&self) -> &Pdf {
        &self.0.0
    }

    pub(crate) fn pages(&self) -> &[Page] {
        self.0.0.pages()
    }
}

#[derive(Default, Debug)]
struct DocumentInfo {
    counter: u64,
    cached_xobjects: HashMap<usize, Ref>,
    requests: Vec<Request>,
}

#[derive(Debug)]
struct Request {
    page: usize,
    target: Ref,
    location: Option<Location>,
}

/// The pages of other PDFs the document draws.
#[derive(Default, Debug)]
pub(crate) struct EmbeddedPdfs {
    infos: HashMap<PdfDocument, DocumentInfo>,
    counter: u64,
}

impl EmbeddedPdfs {
    /// The object a page is embedded as. A page that is requested again gets the same object.
    pub(crate) fn add_xobject(
        &mut self,
        document: &PdfDocument,
        page: usize,
        fresh: Ref,
        location: Option<Location>,
    ) -> Ref {
        let counter = &mut self.counter;
        let info = self.infos.entry(document.clone()).or_insert_with(|| {
            let info = DocumentInfo {
                counter: *counter,
                ..DocumentInfo::default()
            };
            *counter += 1;
            info
        });
        if let Some(cached) = info.cached_xobjects.get(&page) {
            return *cached;
        }
        info.requests.push(Request {
            page,
            target: fresh,
            location,
        });
        info.cached_xobjects.insert(page, fresh);
        fresh
    }

    /// Imports all requested pages. Each result chunk numbers its objects from the serializer
    /// so that they do not clash; the requested pages keep the references handed out earlier.
    pub(crate) fn serialize(self, ser: &mut Serializer) -> Vec<Chunk> {
        let page_tree = ser.page_tree_ref;
        let version = ser.settings.pdf_version();
        let mut entries: Vec<_> = self.infos.into_iter().collect();
        // A stable order, independent of the hash map.
        entries.sort_by_key(|(_, info)| info.counter);
        let mut chunks = Vec::new();
        for (document, info) in entries {
            for request in &info.requests {
                ser.register_validation_error(ValidationError::EmbeddedPDF(request.location));
            }
            let first_location = info.requests.iter().find_map(|request| request.location);
            let pdf = document.pdf();
            let pdf_version = match pdf.version() {
                15 => PdfVersion::Pdf15,
                16 => PdfVersion::Pdf16,
                17 => PdfVersion::Pdf17,
                20 => PdfVersion::Pdf20,
                _ => PdfVersion::Pdf14,
            };
            if version < pdf_version {
                ser.embed_errors.push(Error::Pdf(
                    document.clone(),
                    PdfError::VersionMismatch(pdf_version),
                    first_location,
                ));
                continue;
            }
            let mut importer = PageImporter::new(pdf, ser.chunk_settings);
            let mut mappings = HashMap::with_capacity(info.requests.len() + 1);
            mappings.insert(importer.parent(), page_tree);
            let mut failed = None;
            for request in &info.requests {
                match importer.add(ImportPage::Form(request.page)) {
                    Ok(assigned) => {
                        mappings.insert(assigned, request.target);
                    }
                    Err(error) => {
                        failed = Some((error, request.location));
                        break;
                    }
                }
            }
            if let Some((error, location)) = failed {
                ser.embed_errors
                    .push(Error::Pdf(document.clone(), error.into(), location));
                continue;
            }
            match importer.finish() {
                Ok(original) => {
                    // The requested objects keep their references, every other object gets
                    // a new one from the serializer.
                    let renumbered = original
                        .renumber(|old| *mappings.entry(old).or_insert_with(|| ser.new_ref()));
                    chunks.push(renumbered);
                }
                Err(error) => ser.embed_errors.push(Error::Pdf(
                    document.clone(),
                    error.into(),
                    first_location,
                )),
            }
        }
        chunks
    }
}
