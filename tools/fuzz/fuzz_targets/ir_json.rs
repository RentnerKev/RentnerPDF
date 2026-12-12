//! IR JSON (D-06): decoding, validation and rendering must never panic and
//! never fail with an internal error.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::RenderInput;

#[path = "engine.rs"]
mod engine;

fuzz_target!(|json: &[u8]| {
    engine::render(engine::engine(), RenderInput::new(json));
});
