//! RentnerPDF engine core.
//!
//! The engine turns a document description (the [IR](ir) as JSON, or the
//! React path's [markup]) and the asset buffers it references (images) into
//! PDF bytes: decode and validate, read
//! image headers, style (`className` with Tailwind semantics and typed
//! `style`), lay out into a display list, write with krilla.
//! Bindings for Node-API and WebAssembly live in their own crates and only
//! adapt this API.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod assets;
mod attachments;
mod cancel;
mod channel;
mod decode;
mod diagnostic;
mod display;
mod engine;
mod error;
pub mod ir;
mod layout;
mod limits;
pub mod markup;
mod math;
mod metadata;
mod navigation;
mod parallel;
mod pdf;
mod standard;
mod style;
mod svg;
mod table;
mod tagging;
#[cfg(test)]
mod test_support;
pub mod text;
mod warning;
#[cfg(not(target_arch = "wasm32"))]
mod workers;
mod xml_name;

pub use cancel::CancelToken;
pub use diagnostic::{ImageDiagnostic, ImageEmbedding, WrapDiagnostic, WrapReason};
pub use engine::{
    CacheOptions, Engine, EngineOptions, EngineStats, FontSet, InputFormat, RenderInput,
    RenderOutput, Threads,
};
pub use error::{Error, ErrorCode};
pub use limits::Limits;
pub use style::{DEFAULT_THEME_SCOPE, ThemeOptions, ThemeStylesheet};
pub use text::FontFallbackRule;
pub use warning::{Warning, WarningCode};

/// Returns the version of the engine crate.
///
/// ```
/// assert_eq!(rentnerpdf::engine_version(), env!("CARGO_PKG_VERSION"));
/// ```
#[must_use]
pub fn engine_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
