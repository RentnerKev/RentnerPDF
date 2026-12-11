//! The starting point for reading PDF files.

use crate::syntax::PdfData;
use crate::syntax::object::Object;
use crate::syntax::page::{Page, Pages};
use crate::syntax::xref::XRef;
use rentnerpdf_pdf::syntax::{LoadPdfError as ImportError, Pdf as ImportedPdf};
use std::sync::Arc;

use crate::syntax::metadata::Metadata;

/// A PDF file.
pub struct Pdf {
    version: PdfVersion,
    xref: XRef,
    data: PdfData,
}

/// An error that occurred while loading a PDF file.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum LoadPdfError {
    /// This import path only accepts unencrypted PDFs.
    Encrypted,
    /// The PDF was invalid or could not be parsed due to some other unknown reason.
    Invalid,
}

#[allow(clippy::len_without_is_empty)]
impl Pdf {
    /// Try to read the given PDF file.
    ///
    /// Returns `Err` if it was unable to read it.
    pub fn new(data: impl Into<PdfData>) -> Result<Self, LoadPdfError> {
        let data = data.into();
        let imported = ImportedPdf::new(data.as_ref().to_vec()).map_err(|error| match error {
            ImportError::Invalid => LoadPdfError::Invalid,
            ImportError::Encrypted => LoadPdfError::Encrypted,
        })?;
        Self::from_imported(Arc::new(imported))
    }

    /// Construct typed interpreter views of the pages and index already read for import.
    pub fn from_imported(imported: Arc<ImportedPdf>) -> Result<Self, LoadPdfError> {
        let data = PdfData::from(imported.data().clone());
        let version = match imported.version() {
            11 => PdfVersion::Pdf11,
            12 => PdfVersion::Pdf12,
            13 => PdfVersion::Pdf13,
            14 => PdfVersion::Pdf14,
            15 => PdfVersion::Pdf15,
            16 => PdfVersion::Pdf16,
            17 => PdfVersion::Pdf17,
            20 => PdfVersion::Pdf20,
            _ => PdfVersion::Pdf10,
        };
        Ok(Self {
            xref: XRef::new(imported),
            version,
            data,
        })
    }

    /// Return the number of objects present in the PDF file.
    pub fn len(&self) -> usize {
        self.xref().len()
    }

    /// Return an iterator over all objects defined in the PDF file.
    pub fn objects(&self) -> impl IntoIterator<Item = Object<'_>> {
        self.xref().objects()
    }

    /// Return the version of the PDF file.
    pub fn version(&self) -> PdfVersion {
        self.version
    }

    /// Return the underlying data of the PDF file.
    pub fn data(&self) -> &PdfData {
        &self.data
    }

    /// Return typed views of all pages of the PDF file.
    pub fn pages(&self) -> Pages<'_> {
        Pages::from_xref(&self.xref)
    }

    /// Return the number of pages of the PDF file.
    pub fn page_count(&self) -> usize {
        self.imported().pages().len()
    }

    /// Return a typed view of the page at `index`.
    pub fn page(&self, index: usize) -> Option<Page<'_>> {
        Page::from_xref(&self.xref, index)
    }

    /// Return the xref of the PDF file.
    pub fn xref(&self) -> &XRef {
        &self.xref
    }

    fn imported(&self) -> &ImportedPdf {
        // `from_imported` is the only constructor and always attaches a document.
        self.xref.imported().expect("document attached")
    }

    /// Return the metadata in the document information dictionary of the document.
    pub fn metadata(&self) -> &Metadata {
        self.xref().metadata()
    }
}

/// The version of a PDF document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PdfVersion {
    /// PDF 1.0.
    Pdf10,
    /// PDF 1.1.
    Pdf11,
    /// PDF 1.2.
    Pdf12,
    /// PDF 1.3.
    Pdf13,
    /// PDF 1.4.
    Pdf14,
    /// PDF 1.5.
    Pdf15,
    /// PDF 1.6.
    Pdf16,
    /// PDF 1.7.
    Pdf17,
    /// PDF 2.0.
    Pdf20,
}

#[cfg(test)]
mod tests {
    use super::{LoadPdfError, Pdf, PdfVersion};

    #[test]
    fn issue_49() {
        let _ = Pdf::new(Vec::new());
    }

    fn version(header: &str, catalog_entry: &str) -> Result<PdfVersion, LoadPdfError> {
        let data = format!(
            "%PDF-{header}\n\
             1 0 obj\n<< /Type /Catalog /Pages 2 0 R {catalog_entry} >>\nendobj\n\
             2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
             3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>\nendobj\n\
             trailer\n<< /Root 1 0 R >>\n%%EOF\n"
        );
        Pdf::new(data.into_bytes()).map(|pdf| pdf.version())
    }

    #[test]
    fn pdf_version_header() {
        assert_eq!(version("1.7", ""), Ok(PdfVersion::Pdf17));
    }

    #[test]
    fn pdf_version_catalog() {
        assert_eq!(version("1.4", "/Version /1.7"), Ok(PdfVersion::Pdf17));
    }
}
