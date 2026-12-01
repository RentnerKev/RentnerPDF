//! IR JSON (D-06): decoding, validation and rendering must never panic and
//! never fail with an internal error.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::ErrorCode;

#[path = "engine.rs"]
mod engine;

fuzz_target!(|json: &[u8]| {
    if let Err(error) = engine::engine().render(json) {
        assert_ne!(error.code(), ErrorCode::Internal, "{error}");
    }
});
