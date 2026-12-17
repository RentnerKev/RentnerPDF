//! Page export: copying pages, links, form fields and bookmarks out of any
//! PDF must never panic or fail with an internal error, and the engine can
//! export every result again (seeds: `fixtures/pdf`).
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::{Error, ErrorCode, PageExport, PageSelection};

#[path = "engine.rs"]
mod engine;

fn export(pdf: &[u8], pages: Vec<PageSelection>) -> Result<Vec<u8>, Error> {
    let exported = engine::engine().export_pages(PageExport::new(pdf.to_vec(), pages));
    if let Err(error) = &exported {
        assert_ne!(error.code(), ErrorCode::Internal, "{error}");
    }
    exported
}

fuzz_target!(|pdf: &[u8]| {
    let first = PageSelection::page(0).rotated(90);
    // Documents with one page refuse the second selection.
    let exported =
        export(pdf, vec![PageSelection::page(1), first]).or_else(|_| export(pdf, vec![first]));
    if let Ok(exported) = exported
        && let Err(error) = export(&exported, vec![PageSelection::page(0)])
    {
        assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
    }
});
