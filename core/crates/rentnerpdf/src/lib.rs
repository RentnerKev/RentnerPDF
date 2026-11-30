//! RentnerPDF engine core.
//!
//! The engine turns a document description (the [IR](ir)) into PDF bytes:
//! decode and validate, lay out into a display list, write with krilla.
//! Bindings for Node-API and WebAssembly live in their own crates and only
//! adapt this API.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod decode;
mod display;
mod engine;
mod error;
pub mod ir;
mod layout;
mod limits;
mod pdf;
pub mod text;

pub use engine::{Engine, EngineOptions};
pub use error::{Error, ErrorCode};
pub use limits::Limits;

/// Returns the version of the engine crate.
///
/// ```
/// assert_eq!(rentnerpdf::engine_version(), env!("CARGO_PKG_VERSION"));
/// ```
#[must_use]
pub fn engine_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
