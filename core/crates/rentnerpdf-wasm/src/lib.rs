//! WebAssembly binding for the RentnerPDF engine (browsers, Cloudflare Workers).
//!
//! The TypeScript adapter supplies ordered byte views and assembles the
//! JavaScript results and errors. Rust checks the lengths and channel
//! indices before requesting the buffers. The glue copies each view into
//! an owned Rust allocation. Renders are synchronous, and the adapter
//! reinstantiates the module after a trap.

mod values;

use rentnerpdf::ir::DataChannel;
use rentnerpdf::{Error, ErrorCode, InputFormat, RenderInput};
use wasm_bindgen::prelude::wasm_bindgen;

use values::{
    BufferSource, JsResult, Report, invalid, read_sized, report_output, report_warnings, to_js,
};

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

/// Reads the text, ends and value buffer indices. -1 denotes a missing field.
fn markup_channel(channel: Option<Vec<f64>>) -> JsResult<Option<DataChannel>> {
    let Some(indices) = channel else {
        return Ok(None);
    };
    let [text, ends, values] = indices.as_slice() else {
        return Err(invalid("the channel must have three index fields"));
    };
    let index = |value: f64, key: &str| -> JsResult<Option<u32>> {
        match value {
            -1.0 => Ok(None),
            value if value.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&value) => {
                Ok(Some(value as u32))
            }
            _ => Err(invalid(format!("channel.{key} must be an asset index"))),
        }
    };
    Ok(Some(DataChannel {
        text: index(*text, "text")?,
        ends: index(*ends, "ends")?,
        values: index(*values, "values")?,
    }))
}

/// The IR path of every element of React markup with a `debug` attribute
/// (development builds), so engine errors, warnings and diagnostics can be
/// traced back to components. Invalid markup gives the paths read before
/// the problem.
#[wasm_bindgen(js_name = markupDebugPaths)]
pub fn markup_debug_paths(length: u32, buffers: &BufferSource) -> JsResult<Vec<String>> {
    let limits = rentnerpdf::Limits::default();
    if length as usize > limits.max_input_bytes {
        return Ok(Vec::new());
    }
    let markup = read_sized(buffers, 0, length)?;
    Ok(rentnerpdf::markup::debug_paths(&markup, &limits)
        .into_iter()
        .flat_map(|entry| [entry.path, entry.debug])
        .collect())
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

    /// The font size limit used before the adapter supplies a font buffer.
    #[wasm_bindgen(getter, js_name = maxFontBytes)]
    #[must_use]
    pub fn max_font_bytes(&self) -> f64 {
        self.limits.max_font_bytes as f64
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
                limits.max_image_pixels = limit_u64(value).map_err(to_js)?;
                return Ok(());
            }
            "maxTotalImagePixels" => {
                limits.max_total_image_pixels = limit_u64(value).map_err(to_js)?;
                return Ok(());
            }
            "maxLetterheadParseBytes" => {
                limits.max_letterhead_parse_bytes = limit_u64(value).map_err(to_js)?;
                return Ok(());
            }
            _ => return Err(invalid(format!("unknown limit {name}"))),
        };
        *target = limit_usize(value).map_err(to_js)?;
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
        Self::create(options.unwrap_or_default(), std::iter::empty()).map_err(to_js)
    }

    /// Requests and parses one font at a time in registration order. Each
    /// flag indicates whether the corresponding font is a default face.
    #[wasm_bindgen(js_name = withFonts)]
    pub fn with_fonts(
        options: EngineOptions,
        defaults: Vec<u8>,
        buffers: &BufferSource,
    ) -> JsResult<Engine> {
        let mut failure = None;
        let fonts = defaults.into_iter().enumerate().map(|(index, is_default)| {
            buffers
                .read(index)
                .map(|bytes| (bytes, is_default != 0))
                .map_err(|error| {
                    // Stop registration and return the original JS exception,
                    // including a trap the adapter needs to recover from.
                    failure = Some(error);
                    Error::new(ErrorCode::Internal, "cannot read a registered font")
                })
        });
        let engine = Self::create(options, fonts);
        match failure {
            Some(error) => Err(error),
            None => engine.map_err(to_js),
        }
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
    pub fn register_font(&self, data: Vec<u8>) -> JsResult<()> {
        self.inner.register_font(data).map_err(to_js)
    }

    /// Registers a default font (such as the bundled Noto Sans family); it
    /// serves its family only while no `registerFont` font defines it.
    #[wasm_bindgen(js_name = registerDefaultFont)]
    pub fn register_default_font(&self, data: Vec<u8>) -> JsResult<()> {
        self.inner.register_default_font(data).map_err(to_js)
    }

    /// Renders UTF-8 IR JSON followed by its assets in index order.
    pub fn render(&self, lengths: &[u32], buffers: &BufferSource) -> JsResult<Vec<u8>> {
        let input = self.read_input(lengths, buffers, InputFormat::Json, None)?;
        self.inner.render(input).map_err(to_js)
    }

    /// Shaped run count, hits, misses, image cache bytes, active and queued renders.
    pub fn stats(&self) -> Vec<f64> {
        let stats = self.inner.stats();
        vec![
            stats.shaped_runs as f64,
            stats.shaped_run_hits as f64,
            stats.shaped_run_misses as f64,
            stats.image_cache_bytes as f64,
            stats.renders_active as f64,
            stats.renders_queued as f64,
        ]
    }

    /// `INVALID_THEME` warnings for the parts of the theme the engine could
    /// not read.
    #[wasm_bindgen(js_name = themeWarnings)]
    pub fn theme_warnings(&self, report: &Report) -> JsResult<()> {
        report_warnings(report, self.inner.theme_warnings())
    }

    /// Renders like `render` and reports the page count, warnings and diagnostics.
    #[wasm_bindgen(js_name = renderDetailed)]
    pub fn render_detailed(
        &self,
        lengths: &[u32],
        buffers: &BufferSource,
        report: &Report,
    ) -> JsResult<Vec<u8>> {
        let input = self.read_input(lengths, buffers, InputFormat::Json, None)?;
        report_output(report, self.inner.render_detailed(input).map_err(to_js)?)
    }

    /// Renders the markup of the React path (`@rentnerkev/pdf/react`) to PDF
    /// bytes; `channel` says which assets hold the columnar channel.
    #[wasm_bindgen(js_name = renderMarkup)]
    pub fn render_markup(
        &self,
        lengths: &[u32],
        buffers: &BufferSource,
        channel: Option<Vec<f64>>,
    ) -> JsResult<Vec<u8>> {
        let input = self.read_input(
            lengths,
            buffers,
            InputFormat::Markup,
            markup_channel(channel)?,
        )?;
        self.inner.render(input).map_err(to_js)
    }

    /// Renders markup with the same reporting as `renderDetailed`.
    #[wasm_bindgen(js_name = renderMarkupDetailed)]
    pub fn render_markup_detailed(
        &self,
        lengths: &[u32],
        buffers: &BufferSource,
        channel: Option<Vec<f64>>,
        report: &Report,
    ) -> JsResult<Vec<u8>> {
        let input = self.read_input(
            lengths,
            buffers,
            InputFormat::Markup,
            markup_channel(channel)?,
        )?;
        report_output(report, self.inner.render_detailed(input).map_err(to_js)?)
    }
}

impl Engine {
    fn create(
        options: EngineOptions,
        fonts: impl IntoIterator<Item = Result<(Vec<u8>, bool), Error>>,
    ) -> Result<Self, Error> {
        let mut cache = rentnerpdf::CacheOptions::default();
        if let Some(bytes) = options.image_cache_bytes {
            cache.max_image_bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
        }
        if let Some(runs) = options.shaped_runs_max {
            cache.max_shaped_runs = usize::try_from(runs).unwrap_or(usize::MAX);
        }
        let limits = options.limits;
        let inner = rentnerpdf::Engine::new_with_fonts(
            rentnerpdf::EngineOptions {
                strict: options.strict,
                cache,
                theme: options.theme,
                font_fallback: options.font_fallback,
                limits,
                ..rentnerpdf::EngineOptions::default()
            },
            fonts,
        )?;
        Ok(Self { inner, limits })
    }

    fn read_input(
        &self,
        lengths: &[u32],
        buffers: &BufferSource,
        format: InputFormat,
        channel: Option<DataChannel>,
    ) -> JsResult<RenderInput<'static>> {
        let Some((&input_length, asset_lengths)) = lengths.split_first() else {
            return Err(invalid("the render needs an input buffer"));
        };
        let length = |bytes: &u32| *bytes as usize;
        self.limits
            .check_input_sizes(input_length as usize, asset_lengths.iter().map(length))
            .map_err(to_js)?;
        if let Some(channel) = &channel {
            channel
                .check_buffers(asset_lengths.len(), |index| {
                    asset_lengths.get(index).map(length)
                })
                .map_err(to_js)?;
        }

        let bytes = read_sized(buffers, 0, input_length)?;
        let assets = asset_lengths
            .iter()
            .enumerate()
            .map(|(index, &length)| read_sized(buffers, index + 1, length))
            .collect::<Result<_, _>>()?;
        let input = RenderInput::owned(bytes, format).with_assets(assets);
        Ok(match channel {
            Some(channel) => input.with_channel(channel),
            None => input,
        })
    }
}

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
