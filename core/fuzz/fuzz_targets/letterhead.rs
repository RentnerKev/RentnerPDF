//! Letterhead PDFs: hayro-syntax's parser and the page copy through
//! the page importer must never panic or fail with an internal error (seeds:
//! `fixtures/pdf`).
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::RenderInput;

#[path = "engine.rs"]
mod engine;

fuzz_target!(|pdf: &[u8]| {
    let json = r#"{"v":1,"pages":[{"size":{"width":300,"height":300},"letterhead":{"asset":0},"children":[{"t":"text","text":"Rechnung"}]}]}"#;
    engine::render(
        engine::engine(),
        RenderInput::new(json.as_bytes()).with_assets(vec![pdf.to_vec()]),
    );
});
