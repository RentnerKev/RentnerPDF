//! Page export: copying pages, links, form fields and bookmarks out of any
//! PDF, or out of two copies of it, must never panic or fail with an internal
//! error, and the engine can export every result again. The engine's search
//! for invoice XML, which the `viewer` target runs through the viewer, must
//! not either (seeds: `fixtures/pdf`).
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::{Error, ErrorCode, InvoiceSearch, PageExport, PageSelection, PdfMerge};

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

fn export_again(written: Result<Vec<u8>, Error>) {
    if let Ok(pdf) = written
        && let Err(error) = export(&pdf, vec![PageSelection::page(0)])
    {
        assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
    }
}

fuzz_target!(|pdf: &[u8]| {
    let first = PageSelection::page(0).rotated(90);
    // Documents with one page refuse the second selection.
    let exported =
        export(pdf, vec![PageSelection::page(1), first]).or_else(|_| export(pdf, vec![first]));
    export_again(exported);
    let merge = PdfMerge::new()
        .document(pdf.to_vec())
        .pages(pdf.to_vec(), vec![first]);
    export_again(checked(engine::engine().merge_pdfs(merge)));
    if let Err(error) = engine::engine().invoice_file(InvoiceSearch::new(pdf.to_vec())) {
        assert_ne!(error.code(), ErrorCode::Internal, "{error}");
    }
});
