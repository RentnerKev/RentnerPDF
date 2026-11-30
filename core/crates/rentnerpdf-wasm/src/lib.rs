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

/// Options for a new [`Engine`] besides its fonts.
#[wasm_bindgen]
#[derive(Debug, Clone, Default)]
pub struct EngineOptions {
    strict: bool,
}

#[wasm_bindgen]
impl EngineOptions {
    #[wasm_bindgen(constructor)]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Unknown classes, invalid values and unsupported utilities become
    /// `UNSUPPORTED_CLASS` errors.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn strict(&self) -> bool {
        self.strict
    }

    #[wasm_bindgen(setter)]
    pub fn set_strict(&mut self, strict: bool) {
        self.strict = strict;
    }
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
    pub fn new(options: Option<EngineOptions>) -> Result<Engine, JsError> {
        let options = options.unwrap_or_default();
        rentnerpdf::Engine::new(rentnerpdf::EngineOptions {
            strict: options.strict,
            ..rentnerpdf::EngineOptions::default()
        })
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

    /// Renders like `render` and also returns the page count and warnings.
    #[wasm_bindgen(js_name = renderDetailed)]
    pub fn render_detailed(&self, input: &[u8]) -> Result<RenderResult, JsError> {
        let output = self
            .inner
            .render_detailed(input)
            .map_err(|error| to_js(&error))?;
        Ok(RenderResult {
            page_count: u32::try_from(output.page_count).unwrap_or(u32::MAX),
            warnings: output.warnings.iter().map(RenderWarning::from).collect(),
            pdf: output.pdf,
        })
    }
}

/// The result of `renderDetailed`.
#[wasm_bindgen]
pub struct RenderResult {
    pdf: Vec<u8>,
    page_count: u32,
    warnings: Vec<RenderWarning>,
}

#[wasm_bindgen]
impl RenderResult {
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn pdf(&self) -> Vec<u8> {
        self.pdf.clone()
    }

    #[wasm_bindgen(getter, js_name = pageCount)]
    #[must_use]
    pub fn page_count(&self) -> u32 {
        self.page_count
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn warnings(&self) -> Vec<RenderWarning> {
        self.warnings.clone()
    }
}

/// A warning from `renderDetailed`.
#[wasm_bindgen]
#[derive(Debug, Clone)]
pub struct RenderWarning {
    code: String,
    message: String,
    path: Option<String>,
    class: Option<String>,
    suggestion: Option<String>,
}

impl From<&rentnerpdf::Warning> for RenderWarning {
    fn from(warning: &rentnerpdf::Warning) -> Self {
        Self {
            code: warning.code().as_str().to_owned(),
            message: warning.message().to_owned(),
            path: warning.path().map(str::to_owned),
            class: warning.class().map(str::to_owned),
            suggestion: warning.suggestion().map(str::to_owned),
        }
    }
}

#[wasm_bindgen]
impl RenderWarning {
    /// Stable code such as `UNKNOWN_CLASS`.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn code(&self) -> String {
        self.code.clone()
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn message(&self) -> String {
        self.message.clone()
    }

    /// IR path of the node, for example `pages[0].children[2]`.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn path(&self) -> Option<String> {
        self.path.clone()
    }

    /// The class the warning is about.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn class(&self) -> Option<String> {
        self.class.clone()
    }

    /// A replacement class ("did you mean").
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn suggestion(&self) -> Option<String> {
        self.suggestion.clone()
    }
}
