//! WebAssembly binding for the RentnerPDF engine (browsers, Cloudflare Workers).
//!
//! Engine errors are JavaScript errors with a `rentnerpdf` property that
//! holds their code, message, IR path and details, as in the Node-API
//! binding (see `to_js`). Renders run on the
//! calling thread (the engine has no threads here, and a render cannot be
//! cancelled once it runs); assets (image bytes) travel as separate buffers
//! next to the IR JSON (D-06), or next to the React path's markup
//! (`renderMarkup`, D-09), and are copied into WebAssembly memory once,
//! after the TypeScript backend checked them against `maxInputBytes` and
//! `maxAssetBytes` (memory never shrinks). After a trap, the backend
//! instantiates the module again (`__wbg_reset_state`, scripts/build-wasm.ts).

use js_sys::{Array, Function, Object, Reflect, Uint8Array};
use rentnerpdf::ErrorCode;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::{JsCast, JsValue};

/// What the binding's functions return; an error is the JavaScript error of
/// [`to_js`].
type JsResult<T> = Result<T, JsValue>;

/// The version of the RentnerPDF engine, read into `Engine.version`.
#[wasm_bindgen(js_name = engineVersion)]
#[must_use]
pub fn engine_version() -> String {
    rentnerpdf::engine_version().to_owned()
}

/// The IR version this engine reads; the TypeScript layer refuses an
/// engine that reads another version than it writes.
#[wasm_bindgen(js_name = irVersion)]
#[must_use]
pub fn ir_version() -> u32 {
    rentnerpdf::ir::IR_VERSION
}

/// The JavaScript error for an engine error: an `Error` whose message is the
/// engine's text (`CODE: message (at path)`) and whose `rentnerpdf` property
/// holds the fields the TypeScript layer reads (`web/src/engine/errors.ts`):
/// `code`, `message` without code and path, `path` when known, and
/// `details`, the error's code-specific facts as strings.
fn to_js(error: &rentnerpdf::Error) -> JsValue {
    // Setting a property of a new object cannot fail; without its fields
    // the error would stay a plain `Error` with the engine's text.
    let put = |target: &JsValue, key: &str, value: JsValue| {
        let _ = Reflect::set(target, &key.into(), &value);
    };
    let fields = Object::new();
    put(&fields, "code", error.code().as_str().into());
    put(&fields, "message", error.message().into());
    if let Some(path) = error.path() {
        put(&fields, "path", path.into());
    }
    let mut details = error.details().peekable();
    if details.peek().is_some() {
        let object = Object::new();
        for (name, value) in details {
            put(&object, name, value.into());
        }
        put(&fields, "details", object.into());
    }
    let js = js_sys::Error::new(&error.to_string());
    put(&js, "rentnerpdf", fields.into());
    js.into()
}

fn invalid(message: impl Into<String>) -> JsValue {
    to_js(&rentnerpdf::Error::new(ErrorCode::InvalidDocument, message))
}

/// Reads the channel's metadata before copying any render buffer.
fn markup_channel(channel: &JsValue) -> JsResult<Option<rentnerpdf::ir::DataChannel>> {
    if channel.is_undefined() || channel.is_null() {
        return Ok(None);
    }
    let index = |key: &str| -> JsResult<Option<u32>> {
        let value = Reflect::get(channel, &key.into())
            .map_err(|_| invalid("the channel must be an object"))?;
        if value.is_undefined() {
            return Ok(None);
        }
        value
            .as_f64()
            .filter(|index| index.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(index))
            .map(|index| Some(index as u32))
            .ok_or_else(|| invalid(format!("channel.{key} must be an asset index")))
    };
    Ok(Some(rentnerpdf::ir::DataChannel {
        text: index("text")?,
        ends: index("ends")?,
        values: index("values")?,
    }))
}

/// The IR path of every element of React markup with a `debug` attribute
/// (development builds), so engine errors, warnings and diagnostics can be
/// traced back to components. Invalid markup gives the paths read before
/// the problem.
#[wasm_bindgen(js_name = markupDebugPaths, unchecked_return_type = "DebugPath[]")]
pub fn markup_debug_paths(markup: Uint8Array) -> JsResult<JsValue> {
    let paths = Array::new();
    let limits = rentnerpdf::Limits::default();
    if markup.length() as usize > limits.max_input_bytes {
        return Ok(paths.into());
    }
    for entry in rentnerpdf::markup::debug_paths(&markup.to_vec(), &limits) {
        let object = Object::new();
        set(&object, "path", &entry.path.into())?;
        set(&object, "debug", &entry.debug.into())?;
        paths.push(&object);
    }
    Ok(paths.into())
}

/// Options for a new [`Engine`] besides its fonts.
#[wasm_bindgen]
#[derive(Debug, Clone, Default)]
pub struct EngineOptions {
    strict: bool,
    image_cache_bytes: Option<u32>,
    shaped_runs_max: Option<u32>,
    limits: rentnerpdf::Limits,
    theme: rentnerpdf::ThemeOptions,
    font_fallback: Vec<rentnerpdf::FontFallbackRule>,
}

fn invalid_limit() -> rentnerpdf::Error {
    rentnerpdf::Error::new(
        ErrorCode::InvalidDocument,
        "a resource limit must be non-negative or Infinity",
    )
}

/// Finite values truncate and saturate below the unlimited sentinel.
fn limit_usize(value: f64) -> Result<usize, rentnerpdf::Error> {
    match value {
        f64::INFINITY => Ok(usize::MAX),
        value if value >= 0.0 => Ok((value as usize).min(usize::MAX - 1)),
        _ => Err(invalid_limit()),
    }
}

fn limit_u64(value: f64) -> Result<u64, rentnerpdf::Error> {
    match value {
        f64::INFINITY => Ok(u64::MAX),
        value if value >= 0.0 => Ok((value as u64).min(u64::MAX - 1)),
        _ => Err(invalid_limit()),
    }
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

    /// Shaped runs of text kept between renders; `0` disables the cache.
    /// Default: 16,384.
    #[wasm_bindgen(getter, js_name = shapedRunsMax)]
    #[must_use]
    pub fn shaped_runs_max(&self) -> Option<u32> {
        self.shaped_runs_max
    }

    #[wasm_bindgen(setter, js_name = shapedRunsMax)]
    pub fn set_shaped_runs_max(&mut self, runs: Option<u32>) {
        self.shaped_runs_max = runs;
    }

    /// Adds an ordered list of registered fallback families for a script.
    #[wasm_bindgen(js_name = addFontFallback)]
    pub fn add_font_fallback(
        &mut self,
        script: String,
        families: Vec<String>,
        language: Option<String>,
    ) {
        self.font_fallback.push(rentnerpdf::FontFallbackRule {
            script,
            language,
            families,
        });
    }

    /// Sets one resource limit (D-14) by its TypeScript name, such as
    /// `maxPages`; `Infinity` lifts it.
    #[wasm_bindgen(js_name = setLimit)]
    pub fn set_limit(&mut self, name: &str, value: f64) -> JsResult<()> {
        let limits = &mut self.limits;
        let target = match name {
            "maxInputBytes" => &mut limits.max_input_bytes,
            "maxPages" => &mut limits.max_pages,
            "maxNodes" => &mut limits.max_nodes,
            "maxDepth" => &mut limits.max_depth,
            "maxClassNameBytes" => &mut limits.max_class_name_bytes,
            "maxClasses" => &mut limits.max_classes,
            "maxAssetBytes" => &mut limits.max_asset_bytes,
            "maxSvgElements" => &mut limits.max_svg_elements,
            "maxTextBytes" => &mut limits.max_text_bytes,
            "maxFontBytes" => &mut limits.max_font_bytes,
            "maxImagePixels" => {
                limits.max_image_pixels = limit_u64(value).map_err(|error| to_js(&error))?;
                return Ok(());
            }
            "maxTotalImagePixels" => {
                limits.max_total_image_pixels = limit_u64(value).map_err(|error| to_js(&error))?;
                return Ok(());
            }
            "maxLetterheadParseBytes" => {
                limits.max_letterhead_parse_bytes =
                    limit_u64(value).map_err(|error| to_js(&error))?;
                return Ok(());
            }
            _ => return Err(invalid(format!("unknown limit {name}"))),
        };
        *target = limit_usize(value).map_err(|error| to_js(&error))?;
        Ok(())
    }

    /// Root font size of the theme in CSS pixels; 16 when unset.
    #[wasm_bindgen(getter, js_name = rootFontSize)]
    #[must_use]
    pub fn root_font_size(&self) -> Option<f64> {
        self.theme.root_font_size.map(f64::from)
    }

    #[wasm_bindgen(setter, js_name = rootFontSize)]
    pub fn set_root_font_size(&mut self, size: Option<f64>) {
        // JavaScript numbers are f64; the engine range-checks the f32 size.
        self.theme.root_font_size = size.map(|size| size as f32);
    }

    /// Appends an app stylesheet with its scope selectors; `source` names
    /// it in warnings.
    #[wasm_bindgen(js_name = addThemeStylesheet)]
    pub fn add_theme_stylesheet(
        &mut self,
        css: String,
        scopes: Vec<String>,
        source: Option<String>,
    ) {
        self.theme.stylesheets.push(rentnerpdf::ThemeStylesheet {
            css,
            scopes,
            source,
        });
    }

    /// Appends a JS override such as `--color-brand: #0f766e`; overrides
    /// apply after every stylesheet.
    #[wasm_bindgen(js_name = addThemeVariable)]
    pub fn add_theme_variable(&mut self, name: String, value: String) {
        self.theme.variables.push((name, value));
    }
}

/// An engine with its registered fonts.
#[wasm_bindgen]
pub struct Engine {
    inner: rentnerpdf::Engine,
    /// The engine's limits, for the size checks the TypeScript backend runs
    /// before it copies a document into WebAssembly memory.
    limits: rentnerpdf::Limits,
}

#[wasm_bindgen]
impl Engine {
    /// Creates an engine without fonts; register them with `registerFont`.
    #[wasm_bindgen(constructor)]
    pub fn new(options: Option<EngineOptions>) -> JsResult<Engine> {
        Self::create(options.unwrap_or_default(), None)
    }

    /// Creates an engine with the given (bytes, isDefault) fonts in order.
    #[wasm_bindgen(js_name = withFonts)]
    pub fn with_fonts(
        options: EngineOptions,
        #[wasm_bindgen(unchecked_param_type = "ReadonlyArray<readonly [Uint8Array, boolean]>")]
        fonts: Array,
    ) -> JsResult<Engine> {
        Self::create(options, Some(fonts))
    }

    /// `limits.maxInputBytes` of this engine: the most bytes of IR JSON or
    /// markup a render accepts.
    #[wasm_bindgen(getter, js_name = maxInputBytes)]
    #[must_use]
    pub fn max_input_bytes(&self) -> f64 {
        self.limits.max_input_bytes as f64
    }

    /// `limits.maxAssetBytes` of this engine: the most bytes all asset
    /// buffers of a render may have together.
    #[wasm_bindgen(getter, js_name = maxAssetBytes)]
    #[must_use]
    pub fn max_asset_bytes(&self) -> f64 {
        self.limits.max_asset_bytes as f64
    }

    /// The largest font file this engine accepts, in bytes.
    #[wasm_bindgen(getter, js_name = maxFontBytes)]
    #[must_use]
    pub fn max_font_bytes(&self) -> f64 {
        self.limits.max_font_bytes as f64
    }

    /// Registers a TrueType or OpenType font, also after renders: later
    /// renders use it. The family of the engine's first font is the
    /// default family; later fonts never change it.
    #[wasm_bindgen(js_name = registerFont)]
    pub fn register_font(&self, data: Uint8Array) -> JsResult<()> {
        self.limits
            .check_font_size(data.length() as usize, self.inner.fonts().faces().len())
            .map_err(|error| to_js(&error))?;
        self.inner
            .register_font(data.to_vec())
            .map_err(|error| to_js(&error))
    }

    /// Registers a default font (such as the bundled Noto Sans family); it
    /// serves its family only while no `registerFont` font defines it.
    #[wasm_bindgen(js_name = registerDefaultFont)]
    pub fn register_default_font(&self, data: Uint8Array) -> JsResult<()> {
        self.limits
            .check_font_size(data.length() as usize, self.inner.fonts().faces().len())
            .map_err(|error| to_js(&error))?;
        self.inner
            .register_default_font(data.to_vec())
            .map_err(|error| to_js(&error))
    }

    /// Renders UTF-8 IR JSON to PDF bytes; `assets` are the buffers image
    /// nodes reference by index.
    pub fn render(&self, input: Uint8Array, assets: Option<Vec<Uint8Array>>) -> JsResult<Vec<u8>> {
        let (bytes, assets) = self.copy_input(&input, assets, None)?;
        let input = rentnerpdf::RenderInput::owned(bytes, rentnerpdf::InputFormat::Json)
            .with_assets(assets);
        self.inner.render(input).map_err(|error| to_js(&error))
    }

    /// Cache sizes and hit counts as a plain object, like the Node-API
    /// binding's `stats()`; nothing is queued on WebAssembly.
    #[wasm_bindgen(unchecked_return_type = "EngineStats")]
    pub fn stats(&self) -> JsResult<JsValue> {
        let stats = self.inner.stats();
        let object = Object::new();
        for (key, value) in [
            ("shapedRuns", stats.shaped_runs as f64),
            ("shapedRunHits", stats.shaped_run_hits as f64),
            ("shapedRunMisses", stats.shaped_run_misses as f64),
            ("imageCacheBytes", stats.image_cache_bytes as f64),
            ("rendersActive", stats.renders_active as f64),
            ("rendersQueued", stats.renders_queued as f64),
        ] {
            set(&object, key, &value.into())?;
        }
        Ok(object.into())
    }

    /// `INVALID_THEME` warnings for the parts of the theme the engine could
    /// not read, as plain objects.
    #[wasm_bindgen(js_name = themeWarnings, unchecked_return_type = "RenderWarning[]")]
    pub fn theme_warnings(&self) -> JsResult<JsValue> {
        warning_array(self.inner.theme_warnings()).map(Into::into)
    }

    /// Renders like `render` and also returns the page count, warnings and
    /// wrap diagnostics as a plain object.
    #[wasm_bindgen(js_name = renderDetailed, unchecked_return_type = "RenderResult")]
    pub fn render_detailed(
        &self,
        input: Uint8Array,
        assets: Option<Vec<Uint8Array>>,
    ) -> JsResult<JsValue> {
        let (bytes, assets) = self.copy_input(&input, assets, None)?;
        let input = rentnerpdf::RenderInput::owned(bytes, rentnerpdf::InputFormat::Json)
            .with_assets(assets);
        let output = self
            .inner
            .render_detailed(input)
            .map_err(|error| to_js(&error))?;
        render_result(&output)
    }

    /// Renders the markup of the React path (`@rentnerkev/pdf/react`) to PDF
    /// bytes; `channel` says which assets hold the columnar channel.
    #[wasm_bindgen(js_name = renderMarkup)]
    pub fn render_markup(
        &self,
        markup: Uint8Array,
        assets: Option<Vec<Uint8Array>>,
        #[wasm_bindgen(unchecked_param_type = "DataChannel | undefined")] channel: JsValue,
    ) -> JsResult<Vec<u8>> {
        let channel = markup_channel(&channel)?;
        let (bytes, assets) = self.copy_input(&markup, assets, channel.as_ref())?;
        let input = rentnerpdf::RenderInput::owned(bytes, rentnerpdf::InputFormat::Markup)
            .with_assets(assets);
        let input = if let Some(channel) = channel {
            input.with_channel(channel)
        } else {
            input
        };
        self.inner.render(input).map_err(|error| to_js(&error))
    }

    /// Renders markup like `renderMarkup` and returns the result like
    /// `renderDetailed`.
    #[wasm_bindgen(js_name = renderMarkupDetailed, unchecked_return_type = "RenderResult")]
    pub fn render_markup_detailed(
        &self,
        markup: Uint8Array,
        assets: Option<Vec<Uint8Array>>,
        #[wasm_bindgen(unchecked_param_type = "DataChannel | undefined")] channel: JsValue,
    ) -> JsResult<JsValue> {
        let channel = markup_channel(&channel)?;
        let (bytes, assets) = self.copy_input(&markup, assets, channel.as_ref())?;
        let input = rentnerpdf::RenderInput::owned(bytes, rentnerpdf::InputFormat::Markup)
            .with_assets(assets);
        let input = if let Some(channel) = channel {
            input.with_channel(channel)
        } else {
            input
        };
        let output = self
            .inner
            .render_detailed(input)
            .map_err(|error| to_js(&error))?;
        render_result(&output)
    }
}

type InputBuffers = (Vec<u8>, Vec<Vec<u8>>);

fn invalid_font_record() -> rentnerpdf::Error {
    rentnerpdf::Error::new(ErrorCode::InvalidDocument, "invalid registered font")
}

fn copy_font(bytes: JsValue, limit: usize) -> Result<Vec<u8>, rentnerpdf::Error> {
    let bytes = bytes
        .dyn_into::<Uint8Array>()
        .map_err(|_| invalid_font_record())?;
    let array = Uint8Array::new_with_length(0);
    let prototype = Object::get_prototype_of(array.as_ref());
    let typed_array = Object::get_prototype_of(prototype.as_ref());
    let property = |name: &str| {
        let descriptor = Object::get_own_property_descriptor(&typed_array, &name.into());
        let getter = Reflect::get(&descriptor, &"get".into())?.dyn_into::<Function>()?;
        getter.call0(bytes.as_ref())
    };

    // Use the actual view dimensions, including offsets and lengths wider
    // than a WASM pointer. JS objects can shadow the ordinary properties.
    let length = property("byteLength")
        .ok()
        .and_then(|length| length.as_f64())
        .ok_or_else(invalid_font_record)?;
    if length > limit as f64 {
        return Err(rentnerpdf::Error::new(
            ErrorCode::LimitExceeded,
            format!("font has {length} bytes, the limit is {limit}"),
        ));
    }

    // Make a fixed view over the same bytes so to_vec uses the checked
    // length. No font data is copied on the JavaScript side.
    let view = || {
        let constructor =
            Reflect::get(prototype.as_ref(), &"constructor".into())?.dyn_into::<Function>()?;
        let buffer = property("buffer")?;
        let offset = property("byteOffset")?;
        let args = Array::of3(&buffer, &offset, &length.into());
        Reflect::construct(&constructor, &args)?.dyn_into::<Uint8Array>()
    };
    Ok(view().map_err(|_| invalid_font_record())?.to_vec())
}

impl Engine {
    fn create(options: EngineOptions, fonts: Option<Array>) -> JsResult<Self> {
        let mut cache = rentnerpdf::CacheOptions::default();
        if let Some(bytes) = options.image_cache_bytes {
            cache.max_image_bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
        }
        if let Some(runs) = options.shaped_runs_max {
            cache.max_shaped_runs = usize::try_from(runs).unwrap_or(usize::MAX);
        }
        let limits = options.limits;
        let limit = limits.max_font_bytes;
        let fonts = fonts.iter().flat_map(Array::iter).map(|record| {
            let record = record
                .dyn_into::<Array>()
                .map_err(|_| invalid_font_record())?;
            let is_default = record.get(1).as_bool().ok_or_else(invalid_font_record)?;
            Ok((copy_font(record.get(0), limit)?, is_default))
        });
        rentnerpdf::Engine::new_with_fonts(
            rentnerpdf::EngineOptions {
                strict: options.strict,
                cache,
                theme: options.theme,
                font_fallback: options.font_fallback,
                limits,
                ..rentnerpdf::EngineOptions::default()
            },
            fonts,
        )
        .map(|inner| Self { inner, limits })
        .map_err(|error| to_js(&error))
    }

    fn copy_input(
        &self,
        input: &Uint8Array,
        assets: Option<Vec<Uint8Array>>,
        channel: Option<&rentnerpdf::ir::DataChannel>,
    ) -> JsResult<InputBuffers> {
        let assets = assets.unwrap_or_default();
        let length = |asset: &Uint8Array| asset.length() as usize;
        self.limits
            .check_input_sizes(length(input), assets.iter().map(length))
            .map_err(|error| to_js(&error))?;
        if let Some(channel) = channel {
            channel
                .check_buffers(assets.len(), |index| assets.get(index).map(length))
                .map_err(|error| to_js(&error))?;
        }
        Ok((
            input.to_vec(),
            assets.iter().map(Uint8Array::to_vec).collect(),
        ))
    }
}

/// `renderDetailed`'s plain result object.
fn render_result(output: &rentnerpdf::RenderOutput) -> JsResult<JsValue> {
    let warnings = warning_array(&output.warnings)?;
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
        let page_index = u32::try_from(diagnostic.page_index()).unwrap_or(u32::MAX);
        set(&object, "pageIndex", &page_index.into())?;
        set(&object, "path", &diagnostic.path().into())?;
        set(&object, "reason", &diagnostic.reason().as_str().into())?;
        set(&object, "message", &diagnostic.message().into())?;
        diagnostics.push(&object);
    }
    set(&result, "diagnostics", &diagnostics.into())?;
    Ok(result.into())
}

/// Warnings as plain objects; absent fields are left out.
fn warning_array(warnings: &[rentnerpdf::Warning]) -> JsResult<Array> {
    let array = Array::new();
    for warning in warnings {
        let object = Object::new();
        set(&object, "code", &warning.code().as_str().into())?;
        set(&object, "message", &warning.message().into())?;
        for (key, value) in [
            ("path", warning.path()),
            ("className", warning.class()),
            ("suggestion", warning.suggestion()),
        ] {
            if let Some(value) = value {
                set(&object, key, &value.into())?;
            }
        }
        array.push(&object);
    }
    Ok(array)
}

/// Sets a property of a plain object.
fn set(target: &Object, key: &str, value: &JsValue) -> JsResult<()> {
    Reflect::set(target, &key.into(), value)
        .map(|_| ())
        .map_err(|_| {
            to_js(&rentnerpdf::Error::new(
                ErrorCode::Internal,
                "cannot build the render result",
            ))
        })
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
    pageIndex: number;
    /** IR path of the node, for example `pages[0].children[2]`. */
    path: string;
    /** Stable reason such as `KEEP_WITH_NEXT`. */
    reason: string;
    message: string;
}

/** Where the columnar channel's buffers are among a markup render's assets. */
export interface DataChannel {
    /** Asset index of the text cells (UTF-8). */
    text?: number;
    /** Asset index of the text cells' UTF-16 end offsets (`u32` each). */
    ends?: number;
    /** Asset index of the number cells (`f64` each). */
    values?: number;
}

/** Cache sizes and hit counts, and the renders in progress. */
export interface EngineStats {
    shapedRuns: number;
    shapedRunHits: number;
    shapedRunMisses: number;
    imageCacheBytes: number;
    rendersActive: number;
    rendersQueued: number;
}

/** An element of React markup with a `debug` id and its IR path. */
export interface DebugPath {
    /** IR path, for example `pages[0].children[2]`; `""` for the document. */
    path: string;
    /** The element's `debug` attribute. */
    debug: string;
}

/** A warning from `renderDetailed` or `themeWarnings`. */
export interface RenderWarning {
    /** Stable code such as `UNKNOWN_CLASS`. */
    code: string;
    message: string;
    /** IR path of the node, for example `pages[0].children[2]`. */
    path?: string;
    /** The class the warning is about. */
    className?: string;
    /** A replacement class ("did you mean"). */
    suggestion?: string;
}
"#;

#[cfg(test)]
mod tests {
    use rentnerpdf::ErrorCode;

    use super::{EngineOptions, limit_u64, limit_usize};

    #[test]
    fn invalid_resource_limits_are_rejected() {
        for value in [-1.0, f64::NEG_INFINITY, f64::NAN] {
            assert!(
                limit_usize(value).is_err_and(|error| error.code() == ErrorCode::InvalidDocument)
            );
            assert!(
                limit_u64(value).is_err_and(|error| error.code() == ErrorCode::InvalidDocument)
            );
        }
    }

    #[test]
    fn valid_resource_limits_keep_their_existing_values() {
        let mut options = EngineOptions::new();
        assert_eq!(options.limits, rentnerpdf::Limits::default());
        for (value, expected) in [(0.0, 0), (-0.0, 0), (12.0, 12), (12.5, 12)] {
            assert!(options.set_limit("maxPages", value).is_ok());
            assert_eq!(options.limits.max_pages, expected);
            assert!(options.set_limit("maxImagePixels", value).is_ok());
            assert_eq!(options.limits.max_image_pixels, expected as u64);
        }
        assert!(options.set_limit("maxPages", f64::MAX).is_ok());
        assert_eq!(options.limits.max_pages, usize::MAX - 1);
        assert!(options.set_limit("maxImagePixels", f64::MAX).is_ok());
        assert_eq!(options.limits.max_image_pixels, u64::MAX - 1);
        assert!(options.set_limit("maxPages", f64::INFINITY).is_ok());
        assert_eq!(options.limits.max_pages, usize::MAX);
        assert!(options.set_limit("maxImagePixels", f64::INFINITY).is_ok());
        assert_eq!(options.limits.max_image_pixels, u64::MAX);
    }
}
