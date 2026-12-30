//! Page export: copying pages, links, form fields and bookmarks out of any
//! PDF, or out of two copies of it, must never panic or fail with an internal
//! error, and the engine can export every result again. Its password
//! protection keeps the pages of every result, and refuses other files. The
//! engine's search for invoice XML, which the `viewer` target runs through the
//! viewer, must not panic either (seeds: `fixtures/pdf`).
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::viewer::Document;
use rentnerpdf::{
    Error, ErrorCode, InvoiceSearch, PageExport, PageSelection, PdfEncryption, PdfMerge,
};

#[path = "engine.rs"]
mod engine;

fn checked(written: Result<Vec<u8>, Error>) -> Result<Vec<u8>, Error> {
    if let Err(error) = &written {
        assert_ne!(error.code(), ErrorCode::Internal, "{error}");
    }
    written
}

fn export(pdf: &[u8], pages: Vec<PageSelection>) -> Result<Vec<u8>, Error> {
    checked(engine::engine().export_pages(PageExport::new(pdf.to_vec(), pages)))
}

fn encrypt(pdf: &[u8]) -> Result<Vec<u8>, Error> {
    let encryption = PdfEncryption::new(pdf.to_vec(), "user", "owner", [7; 32]);
    checked(engine::engine().encrypt_pdf(encryption))
}

/// The number of pages for the viewer.
fn pages(opened: Result<Document, rentnerpdf::viewer::Error>) -> Option<usize> {
    opened.ok().map(|document| document.page_count())
}

fn use_again(written: Result<Vec<u8>, Error>) {
    let Ok(pdf) = written else {
        return;
    };
    if let Err(error) = export(&pdf, vec![PageSelection::page(0)]) {
        assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
    }
    match encrypt(&pdf) {
        Ok(protected) => assert_eq!(
            pages(Document::open_with_password(protected, "user")),
            pages(Document::open(pdf)),
        ),
        // Pages can bring streams with an encryption filter of their own.
        Err(error) => assert_eq!(error.code(), ErrorCode::UnsupportedPdf, "{error}"),
    }
}

fuzz_target!(|pdf: &[u8]| {
    let first = PageSelection::page(0).rotated(90);
    // Documents with one page refuse the second selection.
    let exported =
        export(pdf, vec![PageSelection::page(1), first]).or_else(|_| export(pdf, vec![first]));
    use_again(exported);
    let merge = PdfMerge::new()
        .document(pdf.to_vec())
        .pages(pdf.to_vec(), vec![first]);
    use_again(checked(engine::engine().merge_pdfs(merge)));
    let _ = encrypt(pdf);
    if let Err(error) = engine::engine().invoice_file(InvoiceSearch::new(pdf.to_vec())) {
        assert_ne!(error.code(), ErrorCode::Internal, "{error}");
    }
});
