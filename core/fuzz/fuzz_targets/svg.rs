//! SVG assets: the own converter (XML, CSS, path data, transforms, paints,
//! clip paths, text) and the PDF writer's drawing must never panic, hang,
//! overflow the stack or fail with an internal error, whatever the markup
//! (seeds: `fixtures/images`, dictionary: `svg.dict`).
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
