//! Node-API binding for the RentnerPDF engine (Node.js, Bun, Deno).

use napi_derive::napi;

/// Returns the version of the native RentnerPDF engine.
#[napi]
#[must_use]
pub fn engine_version() -> String {
    rentnerpdf::engine_version().to_owned()
}
