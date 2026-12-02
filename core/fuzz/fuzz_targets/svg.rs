//! SVG assets: the own converter (XML, CSS, path data, transforms, paints,
//! clip paths, text) and the PDF writer's drawing must never panic, hang,
//! overflow the stack or fail with an internal error, whatever the markup
//! (seeds: `fixtures/images`, dictionary: `svg.dict`).
#![no_main]

use std::borrow::Cow;

use libfuzzer_sys::fuzz_target;
use rentnerpdf::RenderInput;

#[path = "engine.rs"]
mod engine;

fuzz_target!(|input: &[u8]| {
    // Let path-only seeds reach the path parser without preserving a whole
    // XML document through mutation. Other inputs still exercise XML parsing.
    let svg = match std::str::from_utf8(input) {
        Ok(path) if path.starts_with(['M', 'm']) && !path.contains(['<', '&', '"']) => Cow::Owned(
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg"><path d="{path}"/></svg>"#)
                .into_bytes(),
        ),
        _ => Cow::Borrowed(input),
    };
    let json = engine::document(r#"{"t":"svg","asset":0,"className":"w-[100pt] h-[80pt]"}"#);
    engine::render(
        engine::engine(),
        RenderInput::new(json.as_bytes()).with_assets(vec![svg.into_owned()]),
    );
});
