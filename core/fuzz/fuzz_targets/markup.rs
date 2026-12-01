//! React markup (D-09): decoding must never panic, whatever the bytes, and
//! decoded documents must render or fail with an engine error.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::{ErrorCode, RenderInput};

#[path = "engine.rs"]
mod engine;

fuzz_target!(|markup: &[u8]| {
    let limits = engine::limits();
    let _ = rentnerpdf::markup::debug_paths(markup, &limits);
    match rentnerpdf::markup::to_document(markup, &limits) {
        Ok(_) => {
            if let Err(error) = engine::engine().render(RenderInput::markup(markup)) {
                assert_ne!(error.code(), ErrorCode::Internal, "{error}");
            }
        }
        Err(error) => assert!(
            matches!(
                error.code(),
                ErrorCode::InvalidDocument | ErrorCode::IncompleteRender | ErrorCode::LimitExceeded
            ),
            "{error}"
        ),
    }
});
