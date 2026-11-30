//! RentnerPDF engine core.
//!
//! The engine turns a document description into PDF bytes. Bindings for
//! Node-API and WebAssembly live in their own crates and only adapt this API.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

/// Returns the version of the engine crate.
///
/// ```
/// assert_eq!(rentnerpdf::engine_version(), env!("CARGO_PKG_VERSION"));
/// ```
#[must_use]
pub fn engine_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
