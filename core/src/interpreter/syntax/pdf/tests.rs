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
