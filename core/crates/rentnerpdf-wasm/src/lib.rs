//! WebAssembly binding for the RentnerPDF engine (browsers, Cloudflare Workers).
//!
//! Errors carry the engine's stable code as message prefix
//! (`INVALID_DOCUMENT: …`), as in the Node-API binding.

use wasm_bindgen::prelude::{JsError, wasm_bindgen};

/// Returns the version of the RentnerPDF engine.
#[wasm_bindgen(js_name = engineVersion)]
#[must_use]
pub fn engine_version() -> String {
    rentnerpdf::engine_version().to_owned()
}

fn to_js(error: &rentnerpdf::Error) -> JsError {
    JsError::new(&error.to_string())
}

/// An engine with its registered fonts.
#[wasm_bindgen]
pub struct Engine {
    inner: rentnerpdf::Engine,
}

#[wasm_bindgen]
impl Engine {
    /// Creates an engine without fonts; register them with `registerFont`.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Engine, JsError> {
        rentnerpdf::Engine::new(rentnerpdf::EngineOptions::default())
            .map(|inner| Self { inner })
            .map_err(|error| to_js(&error))
    }

    /// Registers a TrueType or OpenType font; the first one's family is the
    /// default family.
    #[wasm_bindgen(js_name = registerFont)]
    pub fn register_font(&mut self, data: Vec<u8>) -> Result<(), JsError> {
        self.inner
            .register_font(data)
            .map_err(|error| to_js(&error))
    }

    /// Registers a default font (such as the bundled Noto Sans family); it
    /// serves its family only while no `registerFont` font defines it.
    #[wasm_bindgen(js_name = registerDefaultFont)]
    pub fn register_default_font(&mut self, data: Vec<u8>) -> Result<(), JsError> {
        self.inner
            .register_default_font(data)
            .map_err(|error| to_js(&error))
    }

    /// Renders UTF-8 IR JSON to PDF bytes.
    pub fn render(&self, input: &[u8]) -> Result<Vec<u8>, JsError> {
        self.inner.render(input).map_err(|error| to_js(&error))
    }
}
