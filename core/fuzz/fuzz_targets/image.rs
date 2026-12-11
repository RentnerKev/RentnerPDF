//! Raster image assets (PNG, JPEG, GIF, WebP): format sniffing, the engine's
//! own header readers with the check against the pixel limit, and the PDF output's
//! decoders must never panic or fail with an internal error (seeds:
//! `fixtures/images`, dictionary: `dictionaries/image.dict`). Every input
//! reaches the header readers first.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::RenderInput;

#[path = "engine.rs"]
mod engine;

fuzz_target!(|image: &[u8]| {
    let json =
        engine::document(r#"{"t":"image","asset":0,"className":"w-[80pt] h-[60pt] object-cover"}"#);
    engine::render(
        engine::engine(),
        RenderInput::new(json.as_bytes()).with_assets(vec![image.to_vec()]),
    );
});
