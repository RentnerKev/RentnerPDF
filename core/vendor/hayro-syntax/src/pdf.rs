//! The starting point for reading PDF files.

use crate::PdfData;
use crate::object::Object;
use crate::page::Pages;
use crate::page::cached::CachedPages;
use crate::sync::Arc;
use crate::xref::XRef;
use rentnerpdf_syntax::Pdf as ImportedPdf;

use crate::metadata::Metadata;

/// A PDF file.
pub struct Pdf {
    xref: Arc<XRef>,
    version: PdfVersion,
    pages: CachedPages,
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
            rentnerpdf_syntax::LoadPdfError::Invalid => LoadPdfError::Invalid,
            rentnerpdf_syntax::LoadPdfError::Encrypted => LoadPdfError::Encrypted,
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
        let xref = Arc::new(XRef::new(imported));
        let pages = CachedPages::new(xref.clone()).ok_or(LoadPdfError::Invalid)?;
        Ok(Self {
            xref,
            pages,
            version,
            data,
        })
    }

    /// Return the number of objects present in the PDF file.
    pub fn len(&self) -> usize {
        self.xref.len()
    }

    /// Return an iterator over all objects defined in the PDF file.
    pub fn objects(&self) -> impl IntoIterator<Item = Object<'_>> {
        self.xref.objects()
    }

    /// Return the version of the PDF file.
    pub fn version(&self) -> PdfVersion {
        self.version
    }

    /// Return the underlying data of the PDF file.
    pub fn data(&self) -> &PdfData {
        &self.data
    }

    /// Return the pages of the PDF file.
    pub fn pages(&self) -> &Pages<'_> {
        self.pages.get()
    }

    /// Return the xref of the PDF file.
    pub fn xref(&self) -> &XRef {
        &self.xref
    }

    /// Return the metadata in the document information dictionary of the document.
    pub fn metadata(&self) -> &Metadata {
        self.xref.metadata()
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
    use crate::pdf::{Pdf, PdfVersion};

    #[test]
    fn issue_49() {
        let _ = Pdf::new(Vec::new());
    }

    #[test]
    fn pdf_version_header() {
        let data = std::fs::read("../tests/pdfs/other/version_header.pdf").unwrap();
        let pdf = Pdf::new(data).unwrap();

        assert_eq!(pdf.version(), PdfVersion::Pdf17);
    }

    #[test]
    fn pdf_version_catalog() {
        let data = std::fs::read("../tests/pdfs/other/version_catalog.pdf").unwrap();
        let pdf = Pdf::new(data).unwrap();

        assert_eq!(pdf.version(), PdfVersion::Pdf17);
    }
}
