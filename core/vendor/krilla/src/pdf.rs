//! Including other PDF files.


pub use rentnerpdf_pdf::syntax;

use std::collections::HashMap;
use std::fmt::{self, Debug, Display, Formatter};
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::{Arc, OnceLock};

use crate::pdf_writer::Ref;
use rentnerpdf_pdf::import::{ImportError, ImportPage, PageImporter};

use self::syntax::{Page, Pdf};

use crate::chunk_container::{ChunkContainer, EmbeddedPdfChunk};
use crate::configure::{PdfVersion, ValidationError};
use crate::error::{KrillaError, KrillaResult};
use crate::serialize::SerializeContext;
use crate::surface::Location;
use crate::util::{Deferred, Prehashed};

/// An error that can occur when embedding a PDF document.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum PdfError {
    /// A page was requested that doesn't exist.
    InvalidPage(usize),
    /// A page resource contains invalid PDF data.
    InvalidResource,
    /// The PDF version of the embedded PDF is not compatible with the version of the PDF
    /// produced by krilla. This happens if the version of the krilla document is lower than
    /// the one of the embedded PDF.
    ///
    /// The argument indicates the version of the embedded PDF document.
    VersionMismatch(PdfVersion),
}

impl Display for PdfError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            PdfError::InvalidPage(index) => write!(f, "invalid page index {index}"),
            PdfError::InvalidResource => f.write_str("invalid resource in an imported PDF page"),
            PdfError::VersionMismatch(version) => write!(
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
            ImportError::InvalidPage(index) => PdfError::InvalidPage(index),
            ImportError::InvalidResource => PdfError::InvalidResource,
        }
    }
}

struct PdfDocumentRepr(Arc<Pdf>);

impl Debug for PdfDocumentRepr {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "PdfDocumentRepr {{ .. }}")
    }
}

impl Hash for PdfDocumentRepr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.data().as_slice().hash(state);
    }
}

/// An external PDF document.
#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub struct PdfDocument(Arc<Prehashed<PdfDocumentRepr>>);

impl PdfDocument {
    /// Load a new PDF document.
    pub fn new(pdf: Arc<Pdf>) -> PdfDocument {
        Self(Arc::new(Prehashed::new(PdfDocumentRepr(pdf))))
    }

    pub(crate) fn pdf(&self) -> &Pdf {
        &self.0.deref().0
    }

    pub(crate) fn pages(&self) -> &[Page] {
        self.0.deref().0.pages()
    }
}

#[derive(Default, Debug)]
pub(crate) struct PdfDocumentInfo {
    counter: u64,
    cached_xobjects: HashMap<usize, Ref>,
    requests: Vec<PdfImportRequest>,
}

#[derive(Debug)]
struct PdfImportRequest {
    page: ImportPage,
    target: Ref,
    location: Option<Location>,
}

impl PdfDocumentInfo {
    pub(crate) fn new(counter: u64) -> Self {
        Self {
            counter,
            ..Self::default()
        }
    }
}

#[derive(Default, Debug)]
pub(crate) struct PdfSerializerContext {
    infos: HashMap<PdfDocument, PdfDocumentInfo>,
    counter: u64,
}

impl PdfSerializerContext {
    pub(crate) fn add_page(
        &mut self,
        document: &PdfDocument,
        page_index: usize,
        ref_: Ref,
        location: Option<Location>,
    ) {
        // Unlike XObject's, we cannot cache page refs since Acrobat doesn't like duplicate page
        // refs in the page tree.
        let info = self.get_info(document);

        info.requests.push(PdfImportRequest {
            page: ImportPage::Page(page_index),
            target: ref_,
            location,
        });
    }

    fn get_info(&mut self, document: &PdfDocument) -> &mut PdfDocumentInfo {
        self.infos.entry(document.clone()).or_insert_with(|| {
            let info = PdfDocumentInfo::new(self.counter);
            self.counter += 1;

            info
        })
    }

    #[must_use = "This method might not use the original ref and could return a different one that \
    was previously cached."]
    pub(crate) fn add_xobject(
        &mut self,
        document: &PdfDocument,
        page_index: usize,
        ref_: Ref,
        location: Option<Location>,
    ) -> Ref {
        let info = self.get_info(document);

        if let Some(cached_ref) = info.cached_xobjects.get(&page_index) {
            return *cached_ref;
        }

        info.requests.push(PdfImportRequest {
            page: ImportPage::Form(page_index),
            target: ref_,
            location,
        });

        info.cached_xobjects.insert(page_index, ref_);

        ref_
    }

    pub(crate) fn serialize(
        self,
        sc: &mut SerializeContext,
        chunk_container: &mut ChunkContainer,
    ) -> KrillaResult<()> {
        let page_tree_parent_ref = sc.page_tree_ref();
        let krilla_version = sc.serialize_settings().configuration.version();

        let mut entries = self.infos.into_iter().collect::<Vec<_>>();
        // Make sure we always process them in the same order.
        entries.sort_by_key(|(_, doc_info)| doc_info.counter);

        for (doc, info) in entries {
            for request in &info.requests {
                sc.register_validation_error(ValidationError::EmbeddedPDF(request.location))
            }

            let chunk_settings = sc.chunk_settings();

            let deferred_chunk = Deferred::new(move || {
                let first_location = info.requests.iter().find_map(|request| request.location);
                let pdf = doc.pdf();
                let pdf_version = match pdf.version() {
                    15 => PdfVersion::Pdf15,
                    16 => PdfVersion::Pdf16,
                    17 => PdfVersion::Pdf17,
                    20 => PdfVersion::Pdf20,
                    _ => PdfVersion::Pdf14,
                };
                if krilla_version < pdf_version {
                    return Err(KrillaError::Pdf(
                        doc.clone(),
                        PdfError::VersionMismatch(pdf_version),
                        first_location,
                    ));
                }

                // Deferred imports assign chunk-local references. ChunkContainer
                // maps the requested pages and forms to their final references.
                let mut importer = PageImporter::new(pdf, chunk_settings);
                let mut root_ref_mappings = HashMap::with_capacity(info.requests.len() + 1);
                root_ref_mappings.insert(importer.parent(), page_tree_parent_ref);
                for request in info.requests {
                    let assigned = importer
                        .add(request.page)
                        .map_err(|error| KrillaError::Pdf(doc.clone(), error.into(), request.location))?;
                    root_ref_mappings.insert(assigned, request.target);
                }
                let original_chunk = importer
                    .finish()
                    .map_err(|error| KrillaError::Pdf(doc.clone(), error.into(), first_location))?;
                Ok(EmbeddedPdfChunk {
                    root_ref_mappings,
                    original_chunk,
                    new_chunk: OnceLock::new(),
                })
            });

            chunk_container.mixed.embedded_pdfs.push(deferred_chunk);
        }

        Ok(())
    }
}
