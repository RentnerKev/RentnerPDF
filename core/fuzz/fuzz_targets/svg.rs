//! SVG assets: the complexity check, usvg's conversion and krilla-svg's
//! drawing must never panic, hang or fail with an internal error, whatever
//! the markup (seeds: `fixtures/images`, dictionary: `svg.dict`).
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::RenderInput;

#[path = "engine.rs"]
mod engine;

fuzz_target!(|svg: &[u8]| {
    let json = engine::document(r#"{"t":"svg","asset":0,"className":"w-[100pt] h-[80pt]"}"#);
    engine::render(
        engine::engine(),
        RenderInput::new(json.as_bytes()).with_assets(vec![svg.to_vec()]),
    );
});
