//! WebAssembly binding for the RentnerPDF engine (browsers, Cloudflare Workers).
//!
//! Errors carry the engine's stable code as message prefix
//! (`INVALID_DOCUMENT: …`), as in the Node-API binding. Renders run on the
//! calling thread; assets (image bytes) travel as separate buffers next to
//! the IR JSON (D-06) and are copied into WebAssembly memory once.

use js_sys::{Array, Object, Reflect, Uint8Array};
use wasm_bindgen::JsValue;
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

fn render_input(ir: &[u8], assets: Option<Vec<Uint8Array>>) -> rentnerpdf::RenderInput<'_> {
    let assets = assets
        .unwrap_or_default()
        .iter()
        .map(Uint8Array::to_vec)
        .collect();
    rentnerpdf::RenderInput::new(ir).with_assets(assets)
}

/// Options for a new [`Engine`] besides its fonts.
#[wasm_bindgen]
#[derive(Debug, Clone, Default)]
pub struct EngineOptions {
    strict: bool,
    image_cache_bytes: Option<u32>,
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

    /// Approximate memory for decoded images kept between renders; `0`
    /// disables the cache. Default: 64 MiB.
    #[wasm_bindgen(getter, js_name = imageCacheBytes)]
    #[must_use]
    pub fn image_cache_bytes(&self) -> Option<u32> {
        self.image_cache_bytes
    }

    #[wasm_bindgen(setter, js_name = imageCacheBytes)]
    pub fn set_image_cache_bytes(&mut self, bytes: Option<u32>) {
        self.image_cache_bytes = bytes;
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
        let mut cache = rentnerpdf::CacheOptions::default();
        if let Some(bytes) = options.image_cache_bytes {
            cache.max_image_bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
        }
        rentnerpdf::Engine::new(rentnerpdf::EngineOptions {
            strict: options.strict,
            cache,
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

    /// Renders UTF-8 IR JSON to PDF bytes; `assets` are the buffers image
    /// nodes reference by index.
    pub fn render(
        &self,
        input: &[u8],
        assets: Option<Vec<Uint8Array>>,
    ) -> Result<Vec<u8>, JsError> {
        self.inner
            .render(render_input(input, assets))
            .map_err(|error| to_js(&error))
    }

    /// Renders like `render` and also returns the page count, warnings and
    /// wrap diagnostics as a plain object.
    #[wasm_bindgen(js_name = renderDetailed, unchecked_return_type = "RenderResult")]
    pub fn render_detailed(
        &self,
        input: &[u8],
        assets: Option<Vec<Uint8Array>>,
    ) -> Result<JsValue, JsError> {
        let output = self
            .inner
            .render_detailed(render_input(input, assets))
            .map_err(|error| to_js(&error))?;
        let warnings = Array::new();
        for warning in &output.warnings {
            let object = Object::new();
            set(&object, "code", &warning.code().as_str().into())?;
            set(&object, "message", &warning.message().into())?;
            for (key, value) in [
                ("path", warning.path()),
                ("class", warning.class()),
                ("suggestion", warning.suggestion()),
            ] {
                if let Some(value) = value {
                    set(&object, key, &value.into())?;
                }
            }
            warnings.push(&object);
        }
        let result = Object::new();
        set(
            &result,
            "pdf",
            &Uint8Array::from(output.pdf.as_slice()).into(),
        )?;
        let page_count = u32::try_from(output.page_count).unwrap_or(u32::MAX);
        set(&result, "pageCount", &page_count.into())?;
        set(&result, "warnings", &warnings.into())?;
        let diagnostics = Array::new();
        for diagnostic in &output.diagnostics {
            let object = Object::new();
            let page = u32::try_from(diagnostic.page()).unwrap_or(u32::MAX);
            set(&object, "page", &page.into())?;
            set(&object, "path", &diagnostic.path().into())?;
            set(&object, "reason", &diagnostic.reason().as_str().into())?;
            set(&object, "message", &diagnostic.message().into())?;
            diagnostics.push(&object);
        }
        set(&result, "diagnostics", &diagnostics.into())?;
        Ok(result.into())
    }
}

/// Sets a property of a plain object.
fn set(target: &Object, key: &str, value: &JsValue) -> Result<(), JsError> {
    Reflect::set(target, &key.into(), value)
        .map(|_| ())
        .map_err(|_| JsError::new("INTERNAL: cannot build the render result"))
}

#[wasm_bindgen(typescript_custom_section)]
const RESULT_TYPES: &str = r#"
/** The result of `renderDetailed`: plain data, nothing to free. */
export interface RenderResult {
    pdf: Uint8Array;
    pageCount: number;
    warnings: RenderWarning[];
    diagnostics: WrapDiagnostic[];
}

/** Why content moved to another page or was forced onto one. */
export interface WrapDiagnostic {
    /** Index of the output page, from 0. */
    page: number;
    /** IR path of the node, for example `pages[0].children[2]`. */
    path: string;
    /** Stable reason such as `KEEP_WITH_NEXT`. */
    reason: string;
    message: string;
}

/** A warning from `renderDetailed`. */
export interface RenderWarning {
    /** Stable code such as `UNKNOWN_CLASS`. */
    code: string;
    message: string;
    /** IR path of the node, for example `pages[0].children[2]`. */
    path?: string;
    /** The class the warning is about. */
    class?: string;
    /** A replacement class ("did you mean"). */
    suggestion?: string;
}
"#;
