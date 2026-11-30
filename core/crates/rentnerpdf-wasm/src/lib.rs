//! WebAssembly binding for the RentnerPDF engine (browsers, Cloudflare Workers).

use wasm_bindgen::prelude::wasm_bindgen;

/// Returns the version of the RentnerPDF engine.
#[wasm_bindgen(js_name = engineVersion)]
#[must_use]
pub fn engine_version() -> String {
    rentnerpdf::engine_version().to_owned()
}
