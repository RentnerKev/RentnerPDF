//! Font files: unpacking WOFF2 and WOFF, first-party SFNT registration,
//! OpenType shaping and subsetting a font while text is written must never
//! panic or fail with an internal error (seeds: `fixtures/fonts`; the
//! `-stored.woff2` one is not compressed, so changed bytes reach the tables).
//! Registration may refuse a font with `UNSUPPORTED_FONT` or
//! `LIMIT_EXCEEDED`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::{Engine, EngineOptions, ErrorCode, RenderInput};

#[path = "engine.rs"]
mod engine;

const TEXT: &str = r#"{"t":"text","text":"Rechnung fi ffl Ä ß 1234 → مرحبا שלום नमस्ते 你好 😀","className":"text-[11pt] font-bold italic text-justify"}"#;

fuzz_target!(|font: &[u8]| {
    let engine = match Engine::new(EngineOptions {
        fonts: vec![font.to_vec()],
        default_fonts: vec![engine::FONT.to_vec()],
        limits: engine::limits(),
        ..EngineOptions::default()
    }) {
        Ok(engine) => engine,
        Err(error) => {
            assert!(
                matches!(
                    error.code(),
                    ErrorCode::UnsupportedFont | ErrorCode::LimitExceeded
                ),
                "{error}"
            );
            return;
        }
    };
    let json = engine::document(TEXT);
    engine::render(&engine, RenderInput::new(json.as_bytes()));
});
