//! Letterhead PDFs under a standard: the PDF/A redraw interprets the page
//! with `rentnerpdf-interpret`, so fonts, CMaps, colour spaces, ICC profiles
//! and the CCITT, JBIG2, JPEG 2000 and DCT decoders see the input. The render
//! must never panic or fail with an internal error (seeds: `fixtures/pdf`).
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::RenderInput;

#[path = "engine.rs"]
mod engine;

fuzz_target!(|pdf: &[u8]| {
    let json = r#"{"v":1,"meta":{"title":"Invoice","lang":"en"},"standards":["pdf-a-2b"],"pages":[{"size":{"width":300,"height":300},"letterhead":{"asset":0},"children":[{"t":"text","text":"Rechnung"}]}]}"#;
    engine::render(
        engine::engine(),
        RenderInput::new(json.as_bytes()).with_assets(vec![pdf.to_vec()]),
    );
});
