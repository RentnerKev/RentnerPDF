//! Node-API binding for the RentnerPDF engine (Node.js, Bun, Deno).
//!
//! Errors carry the engine's stable code as message prefix
//! (`INVALID_DOCUMENT: …`); the TypeScript layer turns it into
//! `RentnerPdfError.code`. Assets (image bytes) travel as separate buffers
//! next to the IR JSON (D-06), or next to the markup of the React path
//! (`renderMarkup`, D-09).

use std::sync::Arc;

use napi::bindgen_prelude::{AsyncTask, Buffer, Uint8Array};
use napi::{Env, Error, Result, Status, Task};
use napi_derive::napi;

fn to_napi(error: &rentnerpdf::Error) -> Error {
    Error::new(Status::GenericFailure, error.to_string())
}

/// Copies the asset buffers: the engine owns them while it writes the PDF,
/// and borrowed JavaScript memory is only valid during a call.
fn copy_assets(assets: Option<&[Uint8Array]>) -> Vec<Vec<u8>> {
    assets
        .unwrap_or_default()
        .iter()
        .map(|asset| asset.to_vec())
        .collect()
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
#[must_use]
pub fn markup_debug_paths(markup: Uint8Array) -> Vec<NativeDebugPath> {
    rentnerpdf::markup::debug_paths(&markup, &rentnerpdf::Limits::default())
        .into_iter()
        .map(|entry| NativeDebugPath {
            path: entry.path,
            debug: entry.debug,
        })
        .collect()
}

/// What a render task renders: IR JSON, or markup with its channel.
#[derive(Clone, Copy)]
enum Format {
    Json,
    Markup(Option<rentnerpdf::ir::DataChannel>),
}

impl Format {
    fn markup(channel: Option<NativeDataChannel>) -> Self {
        Self::Markup(channel.map(Into::into))
    }

    fn input(self, bytes: &[u8], assets: Vec<Vec<u8>>) -> rentnerpdf::RenderInput<'_> {
        match self {
            Self::Json => rentnerpdf::RenderInput::new(bytes).with_assets(assets),
            Self::Markup(channel) => {
                let input = rentnerpdf::RenderInput::markup(bytes).with_assets(assets);
                match channel {
                    Some(channel) => input.with_channel(channel),
                    None => input,
                }
            }
        }
    }
}

/// Returns the version of the native RentnerPDF engine.
#[napi]
#[must_use]
pub fn engine_version() -> String {
    rentnerpdf::engine_version().to_owned()
}

/// Options for a native engine besides its fonts.
#[napi(object)]
pub struct NativeEngineOptions {
    /// Unknown classes, invalid values and unsupported utilities become errors.
    pub strict: Option<bool>,
    /// Approximate memory for decoded images kept between renders; `0`
    /// disables the cache. Default: 64 MiB.
    pub image_cache_bytes: Option<u32>,
    /// The app theme on top of the built-in Tailwind theme.
    pub theme: Option<NativeTheme>,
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
    pub class: Option<String>,
    /// A replacement class ("did you mean").
    pub suggestion: Option<String>,
}

fn native_warning(warning: &rentnerpdf::Warning) -> NativeWarning {
    NativeWarning {
        code: warning.code().as_str().to_owned(),
        message: warning.message().to_owned(),
        path: warning.path().map(str::to_owned),
        class: warning.class().map(str::to_owned),
        suggestion: warning.suggestion().map(str::to_owned),
    }
}

/// A wrap diagnostic from `renderDetailed`: why content moved to another
/// page or was forced onto one.
#[napi(object)]
pub struct NativeWrapDiagnostic {
    /// Index of the output page, from 0.
    pub page: u32,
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

/// A native engine with its registered fonts; safe to share between renders.
#[napi]
pub struct NativeEngine {
    inner: Arc<rentnerpdf::Engine>,
}

#[napi]
impl NativeEngine {
    /// Creates an engine. The first font's family is the default family;
    /// `defaultFonts` (the bundled Noto Sans family) serve the families
    /// `fonts` does not define.
    #[napi(constructor)]
    pub fn new(
        fonts: Vec<Uint8Array>,
        default_fonts: Option<Vec<Uint8Array>>,
        options: Option<NativeEngineOptions>,
    ) -> Result<Self> {
        let copy = |fonts: &[Uint8Array]| fonts.iter().map(|font| font.to_vec()).collect();
        let mut cache = rentnerpdf::CacheOptions::default();
        if let Some(bytes) = options
            .as_ref()
            .and_then(|options| options.image_cache_bytes)
        {
            cache.max_image_bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
        }
        let (strict, theme) = options.map_or((false, None), |options| {
            (options.strict.unwrap_or(false), options.theme)
        });
        let options = rentnerpdf::EngineOptions {
            fonts: copy(&fonts),
            default_fonts: default_fonts.as_deref().map(copy).unwrap_or_default(),
            strict,
            cache,
            theme: theme_options(theme),
            ..rentnerpdf::EngineOptions::default()
        };
        rentnerpdf::Engine::new(options)
            .map(|engine| Self {
                inner: Arc::new(engine),
            })
            .map_err(|error| to_napi(&error))
    }

    /// `INVALID_THEME` warnings for the parts of the theme the engine
    /// could not read.
    #[napi]
    pub fn theme_warnings(&self) -> Vec<NativeWarning> {
        self.inner
            .theme_warnings()
            .iter()
            .map(native_warning)
            .collect()
    }

    /// Renders UTF-8 IR JSON on the calling thread; `assets` are the
    /// buffers image nodes reference by index.
    #[napi]
    pub fn render_sync(
        &self,
        input: Uint8Array,
        assets: Option<Vec<Uint8Array>>,
    ) -> Result<Buffer> {
        let input = Format::Json.input(&input, copy_assets(assets.as_deref()));
        self.inner
            .render(input)
            .map(Buffer::from)
            .map_err(|error| to_napi(&error))
    }

    /// Renders React markup (`@rentnerkev/pdf/react`) on the calling
    /// thread; `channel` says which assets hold the columnar channel.
    #[napi]
    pub fn render_markup_sync(
        &self,
        markup: Uint8Array,
        assets: Option<Vec<Uint8Array>>,
        channel: Option<NativeDataChannel>,
    ) -> Result<Buffer> {
        let input = Format::markup(channel).input(&markup, copy_assets(assets.as_deref()));
        self.inner
            .render(input)
            .map(Buffer::from)
            .map_err(|error| to_napi(&error))
    }

    /// Renders React markup on the libuv thread pool, like `render`.
    #[napi(ts_return_type = "Promise<Buffer>")]
    pub fn render_markup(
        &self,
        markup: Uint8Array,
        assets: Option<Vec<Uint8Array>>,
        channel: Option<NativeDataChannel>,
    ) -> AsyncTask<RenderTask> {
        AsyncTask::new(RenderTask {
            engine: Arc::clone(&self.inner),
            input: markup.to_vec(),
            assets: copy_assets(assets.as_deref()),
            format: Format::markup(channel),
        })
    }

    /// Renders React markup like `renderDetailed`.
    #[napi(ts_return_type = "Promise<NativeRenderResult>")]
    pub fn render_markup_detailed(
        &self,
        markup: Uint8Array,
        assets: Option<Vec<Uint8Array>>,
        channel: Option<NativeDataChannel>,
    ) -> AsyncTask<RenderDetailedTask> {
        AsyncTask::new(RenderDetailedTask {
            engine: Arc::clone(&self.inner),
            input: markup.to_vec(),
            assets: copy_assets(assets.as_deref()),
            format: Format::markup(channel),
        })
    }

    /// Renders UTF-8 IR JSON on the libuv thread pool. The input and the
    /// assets are copied, because borrowed JavaScript memory is only valid
    /// during the call.
    #[napi(ts_return_type = "Promise<Buffer>")]
    pub fn render(
        &self,
        input: Uint8Array,
        assets: Option<Vec<Uint8Array>>,
    ) -> AsyncTask<RenderTask> {
        AsyncTask::new(RenderTask {
            engine: Arc::clone(&self.inner),
            input: input.to_vec(),
            assets: copy_assets(assets.as_deref()),
            format: Format::Json,
        })
    }

    /// Renders like `render` on the libuv thread pool and also returns the
    /// page count and the warnings.
    #[napi(ts_return_type = "Promise<NativeRenderResult>")]
    pub fn render_detailed(
        &self,
        input: Uint8Array,
        assets: Option<Vec<Uint8Array>>,
    ) -> AsyncTask<RenderDetailedTask> {
        AsyncTask::new(RenderDetailedTask {
            engine: Arc::clone(&self.inner),
            input: input.to_vec(),
            assets: copy_assets(assets.as_deref()),
            format: Format::Json,
        })
    }
}

pub struct RenderTask {
    engine: Arc<rentnerpdf::Engine>,
    input: Vec<u8>,
    assets: Vec<Vec<u8>>,
    format: Format,
}

impl Task for RenderTask {
    type Output = Vec<u8>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Self::Output> {
        let assets = std::mem::take(&mut self.assets);
        self.engine
            .render(self.format.input(&self.input, assets))
            .map_err(|error| to_napi(&error))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(output.into())
    }
}

pub struct RenderDetailedTask {
    engine: Arc<rentnerpdf::Engine>,
    input: Vec<u8>,
    assets: Vec<Vec<u8>>,
    format: Format,
}

impl Task for RenderDetailedTask {
    type Output = rentnerpdf::RenderOutput;
    type JsValue = NativeRenderResult;

    fn compute(&mut self) -> Result<Self::Output> {
        let assets = std::mem::take(&mut self.assets);
        self.engine
            .render_detailed(self.format.input(&self.input, assets))
            .map_err(|error| to_napi(&error))
    }

    fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
        let warnings = output.warnings.iter().map(native_warning).collect();
        let diagnostics = output
            .diagnostics
            .iter()
            .map(|diagnostic| NativeWrapDiagnostic {
                page: u32::try_from(diagnostic.page()).unwrap_or(u32::MAX),
                path: diagnostic.path().to_owned(),
                reason: diagnostic.reason().as_str().to_owned(),
                message: diagnostic.message().to_owned(),
            })
            .collect();
        Ok(NativeRenderResult {
            page_count: u32::try_from(output.page_count).unwrap_or(u32::MAX),
            pdf: output.pdf.into(),
            warnings,
            diagnostics,
        })
    }
}
