//! Node-API binding for the RentnerPDF engine (Node.js, Bun, Deno).
//!
//! Engine errors are JavaScript errors with a `rentnerpdf` property that
//! holds their code, message, IR path and details (see `js_error`); the
//! TypeScript layer turns them into `RentnerPdfError`s. Assets (image bytes) travel as separate buffers
//! next to the IR JSON (D-06), or next to the markup of the React path
//! (`renderMarkup`, D-09). Asynchronous renders run on the engine's own
//! render threads (concurrency model), not on the libuv pool; a
//! `NativeCancelToken` cancels them. Panics become `INTERNAL` errors.
//! `close()` drops the binding's engine handle: later calls fail with
//! `ENGINE_CLOSED`, renders already on the render threads hold their own
//! handle until they finish, and the engine is freed with the last one.

#![deny(unsafe_code)]

mod completion;

use completion::{Completions, OutputKind};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use napi::bindgen_prelude::{Buffer, ClassInstance, FromNapiValue, Object, Uint8ArraySlice};
use napi::{Env, Error, JsValue, Result, Status};
use napi_derive::napi;
use rentnerpdf::ErrorCode;

/// What the binding's own steps return: engine errors stay typed until they
/// reach JavaScript.
type EngineResult<T> = std::result::Result<T, rentnerpdf::Error>;

/// The JavaScript error for an engine error: an `Error` whose message is the
/// engine's text (`CODE: message (at path)`) and whose `rentnerpdf` property
/// holds the fields the TypeScript layer reads (`web/src/engine/errors.ts`):
/// `code`, `message` without code and path, `path` when known, and
/// `details`, the error's code-specific facts as strings.
fn js_error(env: &Env, error: &rentnerpdf::Error) -> Error {
    let built = env
        .create_error(Error::new(Status::GenericFailure, error.to_string()))
        .and_then(|mut object| {
            object.set("rentnerpdf", error_fields(env, error)?)?;
            Ok(object)
        });
    match built {
        Ok(object) => Error::from(object.to_unknown()),
        // The environment cannot build objects (it is shutting down).
        Err(failure) => failure,
    }
}

fn error_fields<'env>(env: &'env Env, error: &rentnerpdf::Error) -> Result<Object<'env>> {
    let mut fields = Object::new(env)?;
    fields.set("code", error.code().as_str())?;
    fields.set("message", error.message())?;
    if let Some(path) = error.path() {
        fields.set("path", path)?;
    }
    let mut details = error.details().peekable();
    if details.peek().is_some() {
        let mut object = Object::new(env)?;
        for (name, value) in details {
            object.set(name, value)?;
        }
        fields.set("details", object)?;
    }
    Ok(fields)
}

fn closed() -> rentnerpdf::Error {
    rentnerpdf::Error::new(
        ErrorCode::EngineClosed,
        "the engine is closed; create a new engine",
    )
}

/// Turns an unwinding engine panic into an `INTERNAL` error at the host boundary.
fn guarded<T>(operation: impl FnOnce() -> EngineResult<T>) -> EngineResult<T> {
    catch_unwind(AssertUnwindSafe(operation)).unwrap_or_else(|payload| {
        let message = payload
            .downcast_ref::<&str>()
            .map(|message| (*message).to_owned())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_owned());
        Err(rentnerpdf::Error::new(
            ErrorCode::Internal,
            format!("the engine panicked: {message}"),
        ))
    })
}

fn check_input(
    engine: &rentnerpdf::Engine,
    input: &[u8],
    assets: &[Uint8ArraySlice<'_>],
) -> EngineResult<()> {
    engine
        .limits()
        .check_input_sizes(input.len(), assets.iter().map(|asset| asset.len()))
}

/// Copies the asset buffers: the engine owns them while it writes the PDF,
/// and borrowed JavaScript memory is only valid during a call.
fn copy_assets(assets: &[Uint8ArraySlice<'_>]) -> Vec<Vec<u8>> {
    assets.iter().map(|asset| asset.to_vec()).collect()
}

/// Where the columnar channel's buffers are among a markup render's
/// assets (IR `DataChannel`): the cells of data-driven tables.
#[napi(object)]
pub struct NativeDataChannel {
    /// Asset index of the text cells (UTF-8).
    pub text: Option<u32>,
    /// Asset index of the text cells' UTF-16 end offsets (`u32` each).
    pub ends: Option<u32>,
    /// Asset index of the number cells (`f64` each).
    pub values: Option<u32>,
}

impl From<NativeDataChannel> for rentnerpdf::ir::DataChannel {
    fn from(channel: NativeDataChannel) -> Self {
        Self {
            text: channel.text,
            ends: channel.ends,
            values: channel.values,
        }
    }
}

/// An element of React markup with a `debug` id and the IR path it
/// decoded to.
#[napi(object)]
pub struct NativeDebugPath {
    /// IR path, for example `pages[0].children[2]`; `""` for the document.
    pub path: String,
    /// The element's `debug` attribute.
    pub debug: String,
}

/// The IR path of every element of React markup with a `debug` attribute
/// (development builds), so engine errors, warnings and diagnostics can be
/// traced back to components. Invalid markup gives the paths read before
/// the problem.
#[napi]
pub fn markup_debug_paths(env: &Env, markup: Uint8ArraySlice<'_>) -> Result<Vec<NativeDebugPath>> {
    guarded(|| {
        Ok(
            rentnerpdf::markup::debug_paths(&markup, &rentnerpdf::Limits::default())
                .into_iter()
                .map(|entry| NativeDebugPath {
                    path: entry.path,
                    debug: entry.debug,
                })
                .collect(),
        )
    })
    .map_err(|error| js_error(env, &error))
}

/// What a render renders: IR JSON, or markup with its channel.
#[derive(Clone, Copy)]
enum Format {
    Json,
    Markup(Option<rentnerpdf::ir::DataChannel>),
}

// Later JS argument conversions (asset array entries and channel/option
// getters) may resize or detach a previously converted view. Re-read its
// handle once all such conversions have completed, before accessing bytes.
fn refresh_view(view: &mut Uint8ArraySlice<'_>) -> Result<()> {
    *view = Uint8ArraySlice::from_unknown(view.to_unknown())?;
    Ok(())
}

impl Format {
    fn refresh_views(
        self,
        input: &mut Uint8ArraySlice<'_>,
        assets: &mut [Uint8ArraySlice<'_>],
    ) -> Result<()> {
        if !assets.is_empty() || matches!(self, Self::Markup(Some(_))) {
            refresh_view(input)?;
            for asset in assets {
                refresh_view(asset)?;
            }
        }
        Ok(())
    }

    fn markup(channel: Option<NativeDataChannel>) -> Self {
        Self::Markup(channel.map(Into::into))
    }

    fn core(self) -> rentnerpdf::InputFormat {
        match self {
            Self::Json => rentnerpdf::InputFormat::Json,
            Self::Markup(_) => rentnerpdf::InputFormat::Markup,
        }
    }

    fn input<'a>(
        self,
        input: rentnerpdf::RenderInput<'a>,
        assets: Vec<Vec<u8>>,
        cancel: Option<rentnerpdf::CancelToken>,
    ) -> rentnerpdf::RenderInput<'a> {
        let mut input = input.with_assets(assets);
        if let Self::Markup(Some(channel)) = self {
            input = input.with_channel(channel);
        }
        match cancel {
            Some(cancel) => input.with_cancel(cancel),
            None => input,
        }
    }
}

/// The version of the native RentnerPDF engine, read into `Engine.version`.
#[napi]
#[must_use]
pub fn engine_version() -> String {
    rentnerpdf::engine_version().to_owned()
}

/// The IR version this engine reads; the TypeScript layer refuses an
/// engine that reads another version than it writes.
#[napi]
#[must_use]
pub fn ir_version() -> u32 {
    rentnerpdf::ir::IR_VERSION
}

/// Cancels the renders it is passed to: they stop at their next page or
/// paragraph and reject with `ABORTED`; renders still waiting for a render
/// thread stop at once.
#[napi]
#[derive(Default)]
pub struct NativeCancelToken {
    token: rentnerpdf::CancelToken,
}

#[napi]
impl NativeCancelToken {
    #[napi(constructor)]
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[napi]
    pub fn cancel(&self) {
        self.token.cancel();
    }

    #[napi(getter)]
    #[must_use]
    pub fn cancelled(&self) -> bool {
        self.token.is_cancelled()
    }
}

/// Resource limits (D-14); absent fields keep their defaults, `Infinity`
/// lifts one.
#[napi(object)]
pub struct NativeLimits {
    pub max_input_bytes: Option<f64>,
    pub max_pages: Option<f64>,
    pub max_nodes: Option<f64>,
    pub max_depth: Option<f64>,
    pub max_class_name_bytes: Option<f64>,
    pub max_classes: Option<f64>,
    pub max_asset_bytes: Option<f64>,
    pub max_image_pixels: Option<f64>,
    pub max_total_image_pixels: Option<f64>,
    pub max_letterhead_parse_bytes: Option<f64>,
    pub max_svg_elements: Option<f64>,
    pub max_text_bytes: Option<f64>,
    pub max_font_bytes: Option<f64>,
}

fn invalid_limit() -> rentnerpdf::Error {
    rentnerpdf::Error::new(
        ErrorCode::InvalidDocument,
        "a resource limit must be non-negative or Infinity",
    )
}

/// Finite values truncate and saturate below the unlimited sentinel.
fn limit_usize(value: Option<f64>, default: usize) -> EngineResult<usize> {
    match value {
        Some(f64::INFINITY) => Ok(usize::MAX),
        Some(value) if value >= 0.0 => Ok((value as usize).min(usize::MAX - 1)),
        Some(_) => Err(invalid_limit()),
        None => Ok(default),
    }
}

fn limit_u64(value: Option<f64>, default: u64) -> EngineResult<u64> {
    match value {
        Some(f64::INFINITY) => Ok(u64::MAX),
        Some(value) if value >= 0.0 => Ok((value as u64).min(u64::MAX - 1)),
        Some(_) => Err(invalid_limit()),
        None => Ok(default),
    }
}

fn limits(limits: Option<&NativeLimits>) -> EngineResult<rentnerpdf::Limits> {
    let defaults = rentnerpdf::Limits::default();
    let Some(limits) = limits else {
        return Ok(defaults);
    };
    Ok(rentnerpdf::Limits {
        max_input_bytes: limit_usize(limits.max_input_bytes, defaults.max_input_bytes)?,
        max_pages: limit_usize(limits.max_pages, defaults.max_pages)?,
        max_nodes: limit_usize(limits.max_nodes, defaults.max_nodes)?,
        max_depth: limit_usize(limits.max_depth, defaults.max_depth)?,
        max_class_name_bytes: limit_usize(
            limits.max_class_name_bytes,
            defaults.max_class_name_bytes,
        )?,
        max_classes: limit_usize(limits.max_classes, defaults.max_classes)?,
        max_asset_bytes: limit_usize(limits.max_asset_bytes, defaults.max_asset_bytes)?,
        max_image_pixels: limit_u64(limits.max_image_pixels, defaults.max_image_pixels)?,
        max_total_image_pixels: limit_u64(
            limits.max_total_image_pixels,
            defaults.max_total_image_pixels,
        )?,
        max_letterhead_parse_bytes: limit_u64(
            limits.max_letterhead_parse_bytes,
            defaults.max_letterhead_parse_bytes,
        )?,
        max_svg_elements: limit_usize(limits.max_svg_elements, defaults.max_svg_elements)?,
        max_text_bytes: limit_usize(limits.max_text_bytes, defaults.max_text_bytes)?,
        max_font_bytes: limit_usize(limits.max_font_bytes, defaults.max_font_bytes)?,
    })
}

/// Options for a native engine besides its fonts.
#[napi(object)]
pub struct NativeEngineOptions {
    /// Unknown classes, invalid values and unsupported utilities become errors.
    pub strict: Option<bool>,
    /// Approximate memory for decoded images kept between renders; `0`
    /// disables the cache. Default: 64 MiB.
    pub image_cache_bytes: Option<u32>,
    /// Shaped runs of text kept between renders; `0` disables the cache.
    /// Default: 16,384.
    pub shaped_runs_max: Option<u32>,
    /// Render threads and the pool size for a render's work units;
    /// absent or `0`: one per core.
    pub threads: Option<u32>,
    pub limits: Option<NativeLimits>,
    /// Ordered preferences for registered font families by script and language.
    pub font_fallback: Option<Vec<NativeFontFallbackRule>>,
    /// The app theme on top of the built-in Tailwind theme.
    pub theme: Option<NativeTheme>,
}

#[napi(object)]
pub struct NativeFontFallbackRule {
    pub script: String,
    pub language: Option<String>,
    pub families: Vec<String>,
}

/// An app theme: stylesheets, then variables, in the documented order.
#[napi(object)]
pub struct NativeTheme {
    pub stylesheets: Vec<NativeThemeStylesheet>,
    pub variables: Vec<NativeThemeVariable>,
    /// Root font size in CSS pixels; 16 when absent.
    pub root_font_size: Option<f64>,
}

/// One app stylesheet with its scope selectors.
#[napi(object)]
pub struct NativeThemeStylesheet {
    pub css: String,
    pub scopes: Vec<String>,
    /// Where the CSS came from, used as the path of its warnings.
    pub source: Option<String>,
}

/// One JS override, such as `--color-brand: #0f766e`.
#[napi(object)]
pub struct NativeThemeVariable {
    pub name: String,
    pub value: String,
}

fn theme_options(theme: Option<NativeTheme>) -> rentnerpdf::ThemeOptions {
    let Some(theme) = theme else {
        return rentnerpdf::ThemeOptions::default();
    };
    rentnerpdf::ThemeOptions {
        stylesheets: theme
            .stylesheets
            .into_iter()
            .map(|stylesheet| rentnerpdf::ThemeStylesheet {
                css: stylesheet.css,
                scopes: stylesheet.scopes,
                source: stylesheet.source,
            })
            .collect(),
        variables: theme
            .variables
            .into_iter()
            .map(|variable| (variable.name, variable.value))
            .collect(),
        // JavaScript numbers are f64; the engine range-checks the f32 size.
        root_font_size: theme.root_font_size.map(|size| size as f32),
    }
}

/// A warning from `renderDetailed` or `themeWarnings`.
#[napi(object)]
pub struct NativeWarning {
    /// Stable code such as `UNKNOWN_CLASS`.
    pub code: String,
    pub message: String,
    /// IR path of the node, for example `pages[0].children[2]`.
    pub path: Option<String>,
    /// The class the warning is about.
    pub class_name: Option<String>,
    /// A replacement class ("did you mean").
    pub suggestion: Option<String>,
}

fn native_warning(warning: &rentnerpdf::Warning) -> NativeWarning {
    NativeWarning {
        code: warning.code().as_str().to_owned(),
        message: warning.message().to_owned(),
        path: warning.path().map(str::to_owned),
        class_name: warning.class().map(str::to_owned),
        suggestion: warning.suggestion().map(str::to_owned),
    }
}

/// A wrap diagnostic from `renderDetailed`: why content moved to another
/// page or was forced onto one.
#[napi(object)]
pub struct NativeWrapDiagnostic {
    /// Index of the output page, from 0.
    pub page_index: u32,
    /// IR path of the node, for example `pages[0].children[2]`.
    pub path: String,
    /// Stable reason such as `KEEP_WITH_NEXT`.
    pub reason: String,
    pub message: String,
}

/// The result of `renderDetailed`.
#[napi(object)]
pub struct NativeRenderResult {
    pub pdf: Buffer,
    pub page_count: u32,
    pub warnings: Vec<NativeWarning>,
    pub diagnostics: Vec<NativeWrapDiagnostic>,
}

fn render_result(output: rentnerpdf::RenderOutput) -> NativeRenderResult {
    let warnings = output.warnings.iter().map(native_warning).collect();
    let diagnostics = output
        .diagnostics
        .iter()
        .map(|diagnostic| NativeWrapDiagnostic {
            page_index: u32::try_from(diagnostic.page_index()).unwrap_or(u32::MAX),
            path: diagnostic.path().to_owned(),
            reason: diagnostic.reason().as_str().to_owned(),
            message: diagnostic.message().to_owned(),
        })
        .collect();
    NativeRenderResult {
        page_count: u32::try_from(output.page_count).unwrap_or(u32::MAX),
        pdf: output.pdf.into(),
        warnings,
        diagnostics,
    }
}

/// Cache numbers and the renders in progress, from `stats()`.
#[napi(object)]
pub struct NativeEngineStats {
    pub shaped_runs: f64,
    pub shaped_run_hits: f64,
    pub shaped_run_misses: f64,
    pub image_cache_bytes: f64,
    pub renders_active: f64,
    pub renders_queued: f64,
}

/// A native engine with its registered fonts and its threads; safe to
/// share between renders until `close()`.
#[napi]
pub struct NativeEngine {
    /// `None` once closed.
    inner: Option<OpenEngine>,
}

struct OpenEngine {
    engine: Arc<rentnerpdf::Engine>,
    completions: Completions,
}

/// What a render job takes to its render thread: owned copies of the
/// JavaScript buffers, and the engine's fonts at the time of the call, so a
/// font registered while the job waits for a thread does not change it.
struct Job {
    input: Vec<u8>,
    assets: Vec<Vec<u8>>,
    format: Format,
    cancel: Option<rentnerpdf::CancelToken>,
    fonts: rentnerpdf::FontSet,
}

impl Job {
    fn new(
        engine: &rentnerpdf::Engine,
        input: &[u8],
        assets: &[Uint8ArraySlice<'_>],
        format: Format,
        cancel: Option<&ClassInstance<'_, NativeCancelToken>>,
    ) -> EngineResult<Self> {
        if let Some(cancel) = cancel {
            cancel.token.check()?;
        }
        check_input(engine, input, assets)?;
        Ok(Self {
            input: input.to_vec(),
            assets: copy_assets(assets),
            format,
            cancel: cancel.map(|cancel| cancel.token.clone()),
            fonts: engine.fonts(),
        })
    }

    fn render(self, engine: &rentnerpdf::Engine) -> EngineResult<rentnerpdf::RenderOutput> {
        let Self {
            input,
            assets,
            format,
            cancel,
            fonts,
        } = self;
        guarded(|| {
            engine.render_detailed(
                format
                    .input(
                        rentnerpdf::RenderInput::owned(input, format.core()),
                        assets,
                        cancel,
                    )
                    .with_fonts(fonts),
            )
        })
    }
}

#[napi]
impl NativeEngine {
    /// Creates an engine. The first font's family is the default family;
    /// `defaultFonts` (the bundled Noto Sans family) serve the families
    /// `fonts` does not define. Threads start with the first render.
    #[napi(constructor)]
    pub fn new<'env>(
        env: &Env,
        mut fonts: Vec<Uint8ArraySlice<'env>>,
        mut default_fonts: Option<Vec<Uint8ArraySlice<'env>>>,
        options: Option<NativeEngineOptions>,
    ) -> Result<Self> {
        for font in fonts.iter_mut().chain(default_fonts.iter_mut().flatten()) {
            refresh_view(font)?;
        }
        let engine =
            Self::create(fonts, default_fonts, options).map_err(|error| js_error(env, &error))?;
        Ok(Self {
            inner: Some(OpenEngine {
                engine: Arc::new(engine),
                completions: Completions::new(env)?,
            }),
        })
    }

    /// Registers another font for the renders called from now on; renders
    /// already called keep their fonts. The default family stays that of
    /// the engine's first font.
    #[napi]
    pub fn register_font(&self, env: &Env, font: Uint8ArraySlice<'_>) -> Result<()> {
        self.engine()
            .and_then(|engine| {
                guarded(|| {
                    engine
                        .limits()
                        .check_font_size(font.len(), engine.fonts().faces().len())?;
                    engine.register_font(font.to_vec())
                })
            })
            .map_err(|error| js_error(env, &error))
    }

    /// Drops this handle to the engine: later calls fail with
    /// `ENGINE_CLOSED`. Renders already called keep the engine alive until
    /// they settle (cancel them with their tokens to stop them sooner);
    /// then its caches and threads are freed. Closing twice does nothing.
    #[napi]
    pub fn close(&mut self) {
        self.inner = None;
    }

    /// Whether `close()` was called.
    #[napi(getter)]
    pub fn closed(&self) -> bool {
        self.inner.is_none()
    }

    /// `INVALID_THEME` warnings for the parts of the theme the engine
    /// could not read.
    #[napi]
    pub fn theme_warnings(&self, env: &Env) -> Result<Vec<NativeWarning>> {
        Ok(self
            .open(env)?
            .theme_warnings()
            .iter()
            .map(native_warning)
            .collect())
    }

    /// The engine's thread count.
    #[napi(getter)]
    pub fn threads(&self, env: &Env) -> Result<u32> {
        Ok(u32::try_from(self.open(env)?.threads()).unwrap_or(u32::MAX))
    }

    /// Cache sizes and hit counts, and the renders in progress.
    #[napi]
    pub fn stats(&self, env: &Env) -> Result<NativeEngineStats> {
        let stats = self.open(env)?.stats();
        Ok(NativeEngineStats {
            shaped_runs: stats.shaped_runs as f64,
            shaped_run_hits: stats.shaped_run_hits as f64,
            shaped_run_misses: stats.shaped_run_misses as f64,
            image_cache_bytes: stats.image_cache_bytes as f64,
            renders_active: stats.renders_active as f64,
            renders_queued: stats.renders_queued as f64,
        })
    }

    /// Renders UTF-8 IR JSON on the calling thread; `assets` are the
    /// buffers image nodes reference by index.
    #[napi]
    pub fn render_sync(
        &self,
        env: &Env,
        input: Uint8ArraySlice<'_>,
        assets: Option<Vec<Uint8ArraySlice<'_>>>,
    ) -> Result<Buffer> {
        self.render_on_caller(env, input, assets, Format::Json)
    }

    /// Renders React markup (`@rentnerkev/pdf/react`) on the calling
    /// thread; `channel` says which assets hold the columnar channel.
    #[napi]
    pub fn render_markup_sync(
        &self,
        env: &Env,
        markup: Uint8ArraySlice<'_>,
        assets: Option<Vec<Uint8ArraySlice<'_>>>,
        channel: Option<NativeDataChannel>,
    ) -> Result<Buffer> {
        self.render_on_caller(env, markup, assets, Format::markup(channel))
    }

    /// Renders UTF-8 IR JSON on the engine's render threads. The input
    /// and the assets are copied, because borrowed JavaScript memory is
    /// only valid during the call.
    #[napi(ts_return_type = "Promise<Buffer>")]
    pub fn render<'env>(
        &self,
        env: &'env Env,
        input: Uint8ArraySlice<'_>,
        assets: Option<Vec<Uint8ArraySlice<'_>>>,
        cancel: Option<ClassInstance<'_, NativeCancelToken>>,
    ) -> Result<Object<'env>> {
        self.spawn(env, input, assets, Format::Json, cancel, OutputKind::Pdf)
    }

    /// Renders like `render` and also returns the page count, the
    /// warnings and the wrap diagnostics.
    #[napi(ts_return_type = "Promise<NativeRenderResult>")]
    pub fn render_detailed<'env>(
        &self,
        env: &'env Env,
        input: Uint8ArraySlice<'_>,
        assets: Option<Vec<Uint8ArraySlice<'_>>>,
        cancel: Option<ClassInstance<'_, NativeCancelToken>>,
    ) -> Result<Object<'env>> {
        self.spawn(
            env,
            input,
            assets,
            Format::Json,
            cancel,
            OutputKind::Detailed,
        )
    }

    /// Renders React markup on the engine's render threads, like `render`.
    #[napi(ts_return_type = "Promise<Buffer>")]
    pub fn render_markup<'env>(
        &self,
        env: &'env Env,
        markup: Uint8ArraySlice<'_>,
        assets: Option<Vec<Uint8ArraySlice<'_>>>,
        channel: Option<NativeDataChannel>,
        cancel: Option<ClassInstance<'_, NativeCancelToken>>,
    ) -> Result<Object<'env>> {
        self.spawn(
            env,
            markup,
            assets,
            Format::markup(channel),
            cancel,
            OutputKind::Pdf,
        )
    }

    /// Renders React markup like `renderDetailed`.
    #[napi(ts_return_type = "Promise<NativeRenderResult>")]
    pub fn render_markup_detailed<'env>(
        &self,
        env: &'env Env,
        markup: Uint8ArraySlice<'_>,
        assets: Option<Vec<Uint8ArraySlice<'_>>>,
        channel: Option<NativeDataChannel>,
        cancel: Option<ClassInstance<'_, NativeCancelToken>>,
    ) -> Result<Object<'env>> {
        self.spawn(
            env,
            markup,
            assets,
            Format::markup(channel),
            cancel,
            OutputKind::Detailed,
        )
    }
}

impl NativeEngine {
    fn create(
        fonts: Vec<Uint8ArraySlice<'_>>,
        default_fonts: Option<Vec<Uint8ArraySlice<'_>>>,
        options: Option<NativeEngineOptions>,
    ) -> EngineResult<rentnerpdf::Engine> {
        let engine_limits = limits(options.as_ref().and_then(|options| options.limits.as_ref()))?;
        guarded(|| {
            for (index, font) in fonts
                .iter()
                .chain(default_fonts.iter().flatten())
                .enumerate()
            {
                engine_limits.check_font_size(font.len(), index)?;
            }
            let copy =
                |fonts: &[Uint8ArraySlice<'_>]| fonts.iter().map(|font| font.to_vec()).collect();
            let mut cache = rentnerpdf::CacheOptions::default();
            let mut threads = rentnerpdf::Threads::Auto;
            let mut strict = false;
            let mut theme = None;
            let mut font_fallback = Vec::new();
            if let Some(options) = options {
                if let Some(bytes) = options.image_cache_bytes {
                    cache.max_image_bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
                }
                if let Some(runs) = options.shaped_runs_max {
                    cache.max_shaped_runs = usize::try_from(runs).unwrap_or(usize::MAX);
                }
                if let Some(count) = options
                    .threads
                    .and_then(|count| usize::try_from(count).ok())
                    .and_then(std::num::NonZeroUsize::new)
                {
                    threads = rentnerpdf::Threads::Count(count);
                }
                strict = options.strict.unwrap_or(false);
                theme = options.theme;
                font_fallback = options
                    .font_fallback
                    .unwrap_or_default()
                    .into_iter()
                    .map(|rule| rentnerpdf::FontFallbackRule {
                        script: rule.script,
                        language: rule.language,
                        families: rule.families,
                    })
                    .collect();
            }
            rentnerpdf::Engine::new(rentnerpdf::EngineOptions {
                fonts: copy(&fonts),
                default_fonts: default_fonts.as_deref().map(copy).unwrap_or_default(),
                font_fallback,
                strict,
                cache,
                theme: theme_options(theme),
                threads,
                limits: engine_limits,
            })
        })
    }

    /// The engine, or `ENGINE_CLOSED` after `close()`.
    fn engine(&self) -> EngineResult<&Arc<rentnerpdf::Engine>> {
        self.inner
            .as_ref()
            .map(|inner| &inner.engine)
            .ok_or_else(closed)
    }

    /// The engine, or the JavaScript `ENGINE_CLOSED` error after `close()`.
    fn open(&self, env: &Env) -> Result<&Arc<rentnerpdf::Engine>> {
        self.engine().map_err(|error| js_error(env, &error))
    }

    /// Renders on the calling thread.
    fn render_on_caller(
        &self,
        env: &Env,
        mut input: Uint8ArraySlice<'_>,
        mut assets: Option<Vec<Uint8ArraySlice<'_>>>,
        format: Format,
    ) -> Result<Buffer> {
        let engine = self.open(env)?;
        let assets = assets.as_deref_mut().unwrap_or_default();
        format.refresh_views(&mut input, assets)?;
        guarded(|| {
            check_input(engine, &input, assets)?;
            let borrowed = match format {
                Format::Json => rentnerpdf::RenderInput::new(&input),
                Format::Markup(_) => rentnerpdf::RenderInput::markup(&input),
            };
            engine.render(format.input(borrowed, copy_assets(assets), None))
        })
        .map(Buffer::from)
        .map_err(|error| js_error(env, &error))
    }

    fn spawn<'env>(
        &self,
        env: &'env Env,
        mut input: Uint8ArraySlice<'_>,
        mut assets: Option<Vec<Uint8ArraySlice<'_>>>,
        format: Format,
        cancel: Option<ClassInstance<'_, NativeCancelToken>>,
        kind: OutputKind,
    ) -> Result<Object<'env>> {
        let open = self
            .inner
            .as_ref()
            .ok_or_else(|| js_error(env, &closed()))?;
        let assets = assets.as_deref_mut().unwrap_or_default();
        format.refresh_views(&mut input, assets)?;
        let job = Job::new(&open.engine, &input, assets, format, cancel.as_ref());
        let (ticket, promise) = open.completions.register(env, kind)?;
        open.engine.spawn(move |engine| {
            ticket.complete(job.and_then(|job| job.render(engine)));
        });
        Ok(promise)
    }
}

#[cfg(test)]
mod tests {
    use rentnerpdf::ErrorCode;

    use super::{limit_u64, limit_usize, limits};

    #[test]
    fn invalid_resource_limits_are_rejected() {
        for value in [-1.0, f64::NEG_INFINITY, f64::NAN] {
            assert!(
                limit_usize(Some(value), 7)
                    .is_err_and(|error| error.code() == ErrorCode::InvalidDocument)
            );
            assert!(
                limit_u64(Some(value), 7)
                    .is_err_and(|error| error.code() == ErrorCode::InvalidDocument)
            );
        }
    }

    #[test]
    fn valid_resource_limits_keep_their_existing_values() {
        assert!(limits(None).is_ok_and(|limits| limits == rentnerpdf::Limits::default()));
        assert_eq!(limit_usize(None, 7).ok(), Some(7));
        assert_eq!(limit_u64(None, 7).ok(), Some(7));
        for (value, expected) in [(0.0, 0), (-0.0, 0), (12.0, 12), (12.5, 12)] {
            assert_eq!(limit_usize(Some(value), 7).ok(), Some(expected));
            assert_eq!(limit_u64(Some(value), 7).ok(), Some(expected as u64));
        }
        assert_eq!(limit_usize(Some(f64::MAX), 7).ok(), Some(usize::MAX - 1));
        assert_eq!(limit_u64(Some(f64::MAX), 7).ok(), Some(u64::MAX - 1));
        assert_eq!(limit_usize(Some(f64::INFINITY), 7).ok(), Some(usize::MAX));
        assert_eq!(limit_u64(Some(f64::INFINITY), 7).ok(), Some(u64::MAX));
    }
}
