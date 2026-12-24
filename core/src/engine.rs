//! The engine: registered fonts, limits, the engine-scoped caches (parsed
//! class strings, shaped runs, decoded images) and, natively, its threads,
//! shared by every render.

mod fonts;

use std::borrow::Cow;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError, RwLock};

pub use fonts::FontSet;

use crate::assets::{self, AssetCache};
use crate::buffers::Buffers;
use crate::cancel::CancelToken;
use crate::decode::decode;
#[cfg(not(rentnerpdf_layout_viewer))]
use crate::decode::decode_markup;
use crate::diagnostic::{ImageDiagnostic, WrapDiagnostic};
use crate::error::{Error, ErrorCode};
use crate::ir::DataChannel;
use crate::layout::{Prepared, Purpose, prepare};
use crate::limits::Limits;
use crate::output::{WriteDocInfo, write};
use crate::parallel::Parallel;
#[cfg(not(target_arch = "wasm32"))]
use crate::parallel::WorkPool;
use crate::progress::{Progress, ProgressSink, RenderStage};
use crate::style::{StyleSystem, ThemeOptions, style_document};
use crate::text::{
    DEFAULT_MAX_RUNS, FaceInfo, FontFallbackRule, FontOrigin, FontRegistry, Paragraph,
    ParagraphStyle, RunCache, TextContext, Typesetter,
};
use crate::warning::Warning;
#[cfg(not(target_arch = "wasm32"))]
use crate::workers::Workers;

/// Gives every engine an id, so a [`FontSet`] cannot reach another engine.
static NEXT_ENGINE: AtomicU64 = AtomicU64::new(1);

/// Options for [`Engine::new`].
#[derive(Debug, Clone, Default)]
pub struct EngineOptions {
    /// TrueType or OpenType font files. The first one's family is the default
    /// family; every font serves as fallback for characters other fonts lack.
    pub fonts: Vec<Vec<u8>>,
    /// Fonts for families that `fonts` does not define, such as the Noto Sans
    /// family bundled with the npm package (D-21). Their first family is the
    /// default family when `fonts` is empty.
    pub default_fonts: Vec<Vec<u8>>,
    /// Registered fallback families by script and language. The explicit
    /// `font-family` stack comes first, then matching rules (most specific
    /// language first), then the implicit default and registration order.
    pub font_fallback: Vec<FontFallbackRule>,
    pub limits: Limits,
    /// Turns the warnings `UNKNOWN_CLASS`, `INVALID_VALUE` and
    /// `UNSUPPORTED_CLASS` into [`ErrorCode::UnsupportedClass`](crate::ErrorCode::UnsupportedClass)
    /// errors, and in tagged documents `UNKNOWN_ROLE` and `MISSING_ALT_TEXT`
    /// into [`ErrorCode::InvalidDocument`](crate::ErrorCode::InvalidDocument)
    /// errors; `IGNORED_VARIANT` and `NO_EFFECT` stay warnings.
    pub strict: bool,
    pub cache: CacheOptions,
    /// The app theme on top of the built-in Tailwind theme (D-22). Problems
    /// in it never fail [`Engine::new`]; they are [`Engine::theme_warnings`].
    pub theme: ThemeOptions,
    /// Threads of a native engine; WebAssembly renders on the calling
    /// thread.
    pub threads: Threads,
}

/// How many threads a native engine uses: at most this many renders run at
/// the same time on [`Engine::spawn`], and each render hands independent
/// work (shaping the paragraphs of a document) to a pool of this size. The
/// output is the same for every thread count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Threads {
    /// One per available core ([`std::thread::available_parallelism`]).
    #[default]
    Auto,
    Count(NonZeroUsize),
}

impl Threads {
    /// The thread count; always 1 on WebAssembly.
    #[must_use]
    pub fn resolve(self) -> usize {
        if cfg!(target_arch = "wasm32") {
            return 1;
        }
        match self {
            Self::Auto => std::thread::available_parallelism().map_or(1, NonZeroUsize::get),
            Self::Count(count) => count.get(),
        }
    }
}

/// Sizes of the engine-scoped caches. They never change the output: a
/// render with a cold, a warm or a disabled cache produces the same bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheOptions {
    /// Approximate memory for decoded images by content (D-11), so repeated
    /// renders and repeated assets reuse them; least recently used images
    /// go first. `0` disables the cache. Default: 64 MiB.
    pub max_image_bytes: usize,
    /// Shaped runs of text (up to 256 bytes each: labels, table cells,
    /// short lines), found by font, script, language, features and text, so
    /// a repeated text is shaped once per engine; runs not used for a while
    /// go first. `0` disables the cache. Default: 16,384 runs (about 4 MiB
    /// for runs of 20 characters).
    pub max_shaped_runs: usize,
}

impl Default for CacheOptions {
    fn default() -> Self {
        Self {
            max_image_bytes: assets::DEFAULT_MAX_BYTES,
            max_shaped_runs: DEFAULT_MAX_RUNS,
        }
    }
}

/// What [`Engine::stats`] reports.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct EngineStats {
    /// Runs in the shaped-run cache.
    pub shaped_runs: usize,
    /// Runs found in the cache since the engine was created.
    pub shaped_run_hits: u64,
    /// Cacheable runs that had to be shaped.
    pub shaped_run_misses: u64,
    /// Approximate memory of the cached images, SVGs and letterhead PDFs.
    pub image_cache_bytes: usize,
    /// Renders running right now, on any thread.
    pub renders_active: usize,
    /// Jobs of [`Engine::spawn`] waiting for a render thread.
    pub renders_queued: usize,
}

/// What [`Engine::render`] renders: UTF-8 IR JSON or the React path's
/// [markup](crate::markup), and the asset buffers its nodes reference by
/// index (image nodes' `asset`). Assets travel next to the document, never
/// inside it (D-06).
///
/// ```
/// use rentnerpdf::{InputFormat, RenderInput};
///
/// let json = br#"{"v":1,"pages":[{}]}"#;
/// let plain = RenderInput::from(json);
/// let with_assets = RenderInput::new(json).with_assets(vec![vec![0x89, b'P', b'N', b'G']]);
/// assert_eq!(plain.ir(), with_assets.ir());
///
/// let markup = RenderInput::markup(b"<rpdf-document><rpdf-page></rpdf-page></rpdf-document>");
/// assert_eq!(markup.format(), InputFormat::Markup);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderInput<'a> {
    ir: Cow<'a, [u8]>,
    assets: Vec<Vec<u8>>,
    format: InputFormat,
    channel: Option<DataChannel>,
    cancel: Option<CancelToken>,
    progress: Option<ProgressSink>,
    fonts: Option<FontSet>,
}

/// How the document of a [`RenderInput`] is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InputFormat {
    /// IR JSON (D-06).
    #[default]
    Json,
    /// The markup `@rentnerkev/pdf/react` renders with React (D-09).
    Markup,
}

impl<'a> RenderInput<'a> {
    /// IR JSON without assets.
    #[must_use]
    pub fn new(ir: &'a [u8]) -> Self {
        Self {
            ir: Cow::Borrowed(ir),
            assets: Vec::new(),
            format: InputFormat::Json,
            channel: None,
            cancel: None,
            progress: None,
            fonts: None,
        }
    }

    /// React markup without assets (see [`crate::markup`]).
    #[must_use]
    pub fn markup(markup: &'a [u8]) -> Self {
        Self {
            format: InputFormat::Markup,
            ..Self::new(markup)
        }
    }

    /// Takes ownership of the document buffer. Bindings use this to release
    /// their copy as soon as the JSON or markup has been decoded.
    #[must_use]
    pub fn owned(bytes: Vec<u8>, format: InputFormat) -> RenderInput<'static> {
        RenderInput {
            ir: Cow::Owned(bytes),
            format,
            ..RenderInput::new(&[])
        }
    }

    /// The asset buffers, in the order image nodes' `asset` indices refer to.
    #[must_use]
    pub fn with_assets(mut self, assets: Vec<Vec<u8>>) -> Self {
        self.assets = assets;
        self
    }

    /// Markup only: where the columnar channel's buffers are among the
    /// assets, for the cells of data-driven tables. JSON documents carry
    /// it in their `channel` field; rendering JSON with a channel here is
    /// an error.
    #[must_use]
    pub fn with_channel(mut self, channel: DataChannel) -> Self {
        self.channel = Some(channel);
        self
    }

    /// Cancels the render when `token` is cancelled: it stops at its next
    /// page or paragraph with [`ErrorCode::Aborted`].
    #[must_use]
    pub fn with_cancel(mut self, token: CancelToken) -> Self {
        self.cancel = Some(token);
        self
    }

    /// Reports the render's progress to `sink`: its stage, its pages and an
    /// estimated fraction, see [`ProgressSink`]. The output stays the same.
    ///
    /// **Experimental:** exempt from SemVer in 1.x until promoted: the
    /// stages and their shares of the fraction may change.
    #[must_use]
    pub fn with_progress(mut self, sink: ProgressSink) -> Self {
        self.progress = Some(sink);
        self
    }

    /// Renders with `fonts`, a set the same engine returned from
    /// [`Engine::fonts`] earlier, instead of the fonts the engine has when
    /// the render starts. Bindings that queue renders for a thread take the
    /// set when the render is called, so a font registered meanwhile does
    /// not change the output. A set of another engine fails the render with
    /// [`ErrorCode::InvalidDocument`].
    ///
    /// **Experimental:** exempt from SemVer in 1.x until promoted, like
    /// [`FontSet`].
    #[must_use]
    pub fn with_fonts(mut self, fonts: FontSet) -> Self {
        self.fonts = Some(fonts);
        self
    }

    /// The document bytes: IR JSON or markup, see [`RenderInput::format`].
    #[must_use]
    pub fn ir(&self) -> &[u8] {
        &self.ir
    }

    #[must_use]
    pub fn assets(&self) -> &[Vec<u8>] {
        &self.assets
    }

    #[cfg(feature = "live-preview")]
    pub(crate) fn take_assets(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.assets)
    }

    /// A copy that borrows the document and has no assets.
    #[cfg(feature = "live-preview")]
    pub(crate) fn without_assets(&self) -> RenderInput<'_> {
        RenderInput {
            ir: Cow::Borrowed(&self.ir),
            assets: Vec::new(),
            format: self.format,
            channel: self.channel,
            cancel: self.cancel.clone(),
            progress: self.progress.clone(),
            fonts: self.fonts.clone(),
        }
    }

    #[must_use]
    pub fn format(&self) -> InputFormat {
        self.format
    }

    #[must_use]
    pub fn cancel_token(&self) -> Option<&CancelToken> {
        self.cancel.as_ref()
    }

    #[must_use]
    pub fn progress_sink(&self) -> Option<&ProgressSink> {
        self.progress.as_ref()
    }
}

/// IR JSON without assets, for example `&json` or `json.as_bytes()`.
impl<'a, T: AsRef<[u8]> + ?Sized> From<&'a T> for RenderInput<'a> {
    fn from(ir: &'a T) -> Self {
        Self::new(ir.as_ref())
    }
}

/// The result of [`Engine::render_detailed`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RenderOutput {
    pub pdf: Vec<u8>,
    pub page_count: usize,
    /// Problems the engine worked around, in document order; a problem that
    /// repeats (the same class on many nodes) is reported once, at its first node.
    pub warnings: Vec<Warning>,
    /// Why content moved to another page or was forced onto one, in the
    /// order pagination met them.
    pub diagnostics: Vec<WrapDiagnostic>,
    /// Raster placements, in output page and drawing order.
    pub image_diagnostics: Vec<ImageDiagnostic>,
}

/// Renders IR documents to PDF bytes.
///
/// One instance serves concurrent renders from several threads; natively it
/// also owns threads for them ([`Engine::spawn`]). Fonts can be registered
/// while renders run: each render keeps the [`FontSet`] it started with
/// (or the one it was pinned to), and later renders use the new font.
pub struct Engine {
    id: u64,
    /// The current fonts; registering swaps in a grown copy.
    fonts: RwLock<FontSet>,
    /// Serializes registrations, so none is lost while another parses its
    /// font outside the `fonts` lock.
    registering: Mutex<()>,
    limits: Limits,
    strict: bool,
    styles: StyleSystem,
    theme_warnings: Vec<Warning>,
    assets: AssetCache,
    runs: RunCache,
    /// The large buffers of finished renders for the next ones.
    buffers: Arc<Buffers>,
    threads: usize,
    /// Shared admission and thread budget for the work units of renders.
    #[cfg(not(target_arch = "wasm32"))]
    pool: WorkPool,
    #[cfg(not(target_arch = "wasm32"))]
    workers: Workers,
    active: AtomicUsize,
}

/// Counts a render as active while it lives.
struct Active<'a>(&'a AtomicUsize);

impl<'a> Active<'a> {
    fn new(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::Relaxed);
        Self(counter)
    }
}

impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Engine {
    /// Creates an engine and registers the given fonts. Threads start when
    /// the first render needs them.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::UnsupportedFont`](crate::ErrorCode::UnsupportedFont) if a font cannot be parsed,
    /// [`ErrorCode::LimitExceeded`] beyond [`Limits::max_font_bytes`], or
    /// [`ErrorCode::InvalidDocument`] for an invalid font fallback rule.
    pub fn new(options: EngineOptions) -> Result<Self, Error> {
        Self::new_with_fonts(options, std::iter::empty())
    }

    /// Binding constructor: after the fonts in `options`, registers a lazy,
    /// ordered sequence of (bytes, is_default) fonts. Fetching one item at a
    /// time lets the binding check lengths before copying, and stops at the
    /// first load or parse error. Only the complete registry is published.
    #[doc(hidden)]
    pub fn new_with_fonts(
        options: EngineOptions,
        fonts: impl IntoIterator<Item = Result<(Vec<u8>, bool), Error>>,
    ) -> Result<Self, Error> {
        let (styles, theme_warnings) = StyleSystem::from_options(&options.theme);
        let threads = options.threads.resolve();
        let id = NEXT_ENGINE.fetch_add(1, Ordering::Relaxed);
        let mut registry = FontRegistry::with_fallback(options.font_fallback)?;
        let mut generation = 0;
        let configured = options
            .fonts
            .into_iter()
            .map(|font| Ok((font, false)))
            .chain(
                options
                    .default_fonts
                    .into_iter()
                    .map(|font| Ok((font, true))),
            );
        for font in configured.chain(fonts) {
            let (font, is_default) = font?;
            let origin = if is_default {
                FontOrigin::Default
            } else {
                FontOrigin::User
            };
            options
                .limits
                .check_font_size(font.len(), registry.infos().len())?;
            registry.register(font, origin)?;
            generation += 1;
        }
        let assets = AssetCache::new(options.cache.max_image_bytes);
        if generation != 0 {
            assets.fonts_changed(generation);
        }
        Ok(Self {
            id,
            fonts: RwLock::new(FontSet::new(id, generation, registry)),
            registering: Mutex::new(()),
            limits: options.limits,
            strict: options.strict,
            styles,
            theme_warnings,
            assets,
            runs: RunCache::new(options.cache.max_shaped_runs),
            buffers: Arc::default(),
            threads,
            #[cfg(not(target_arch = "wasm32"))]
            pool: WorkPool::new(threads),
            #[cfg(not(target_arch = "wasm32"))]
            workers: Workers::new(threads),
            active: AtomicUsize::new(0),
        })
    }

    /// Registers another font, also while renders run: renders that already
    /// started keep their fonts, later renders use it too. It works like a
    /// font appended to [`EngineOptions::fonts`], except that the default
    /// family stays the family of the engine's first font: a font of a new
    /// family adds that family and comes last in the fallback chain, a font
    /// of a family registered before adds a face to it, and a family the
    /// default fonts define is replaced by the new one.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::UnsupportedFont`](crate::ErrorCode::UnsupportedFont) if the font cannot be parsed,
    /// [`ErrorCode::LimitExceeded`] beyond [`Limits::max_font_bytes`]. The
    /// engine's fonts are unchanged then.
    pub fn register_font(&self, data: Vec<u8>) -> Result<(), Error> {
        self.register(data, FontOrigin::User)
    }

    /// Registers a default font: it serves its family only while no font
    /// registered with [`Engine::register_font`] defines that family.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::UnsupportedFont`](crate::ErrorCode::UnsupportedFont) if the font cannot be parsed,
    /// [`ErrorCode::LimitExceeded`] beyond [`Limits::max_font_bytes`].
    pub fn register_default_font(&self, data: Vec<u8>) -> Result<(), Error> {
        self.register(data, FontOrigin::Default)
    }

    /// Parses the font into a copy of the current set and swaps it in.
    fn register(&self, data: Vec<u8>, origin: FontOrigin) -> Result<(), Error> {
        let _registering = self
            .registering
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let current = self.fonts();
        self.limits
            .check_font_size(data.len(), current.faces().len())?;
        let mut registry = current.registry().clone();
        registry.register(data, origin)?;
        let next = FontSet::new(self.id, current.generation() + 1, registry);
        let generation = next.generation();
        // Nobody panics while holding the lock: it guards a clone and a swap.
        *self.fonts.write().unwrap_or_else(PoisonError::into_inner) = next;
        self.assets.fonts_changed(generation);
        Ok(())
    }

    /// The resource limits used by this engine.
    #[must_use]
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// The engine's current fonts: what renders that start now use.
    #[must_use]
    pub fn fonts(&self) -> FontSet {
        self.fonts
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The `INVALID_THEME` warnings for the parts of
    /// [`EngineOptions::theme`] the engine could not read, such as malformed
    /// CSS, invalid token values or undefined variables. `strict` does not
    /// turn them into errors.
    #[must_use]
    pub fn theme_warnings(&self) -> &[Warning] {
        &self.theme_warnings
    }

    /// What the engine read from every registered font, in registration order
    /// (the order of [`FontId`](crate::text::FontId)); see also
    /// [`FontSet::faces`].
    #[must_use]
    pub fn faces(&self) -> Vec<FaceInfo> {
        self.fonts().faces().cloned().collect()
    }

    /// The thread count of [`EngineOptions::threads`]; always 1 on
    /// WebAssembly.
    #[must_use]
    pub fn threads(&self) -> usize {
        self.threads
    }

    /// Sizes and hit counts of the caches, and the renders in progress.
    #[must_use]
    pub fn stats(&self) -> EngineStats {
        let runs = self.runs.stats();
        EngineStats {
            shaped_runs: runs.entries,
            shaped_run_hits: runs.hits,
            shaped_run_misses: runs.misses,
            image_cache_bytes: self.assets.bytes(),
            renders_active: self.active.load(Ordering::Relaxed),
            #[cfg(not(target_arch = "wasm32"))]
            renders_queued: self.workers.queued(),
            #[cfg(target_arch = "wasm32")]
            renders_queued: 0,
        }
    }

    /// Runs `job` on one of the engine's render threads and returns at
    /// once. At most [`Engine::threads`] jobs run at the same time; the
    /// others wait in arrival order. The Node-API binding renders on these
    /// threads, so renders do not block the caller. Concurrent renders use
    /// their calling threads. Each job should catch its own panics. The
    /// worker survives a panic.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn spawn(self: &Arc<Self>, job: impl FnOnce(&Self) + Send + 'static) {
        let engine = Arc::clone(self);
        self.workers.spawn(Box::new(move || job(&engine)));
    }

    /// Like [`Engine::spawn`] for a job of about a millisecond that a render
    /// needs before it can be queued. It does not wait for the queued
    /// renders: while all render threads are busy, one more thread runs it.
    #[cfg(all(not(target_arch = "wasm32"), any(test, rentnerpdf_napi)))]
    pub(crate) fn spawn_check(self: &Arc<Self>, job: impl FnOnce(&Self) + Send + 'static) {
        let engine = Arc::clone(self);
        self.workers.spawn_check(Box::new(move || job(&engine)));
    }

    /// Selects the work pool for one active render. Each dispatch checks
    /// again so that overlapping renders use their calling threads.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn parallel_pool(&self) -> Option<&WorkPool> {
        (self.threads > 1 && self.active.load(Ordering::Relaxed) <= 1).then_some(&self.pool)
    }

    /// Where a binding returns the file of a render once it has copied it.
    #[cfg(all(not(target_arch = "wasm32"), any(test, rentnerpdf_napi)))]
    pub(crate) fn buffers(&self) -> &Arc<Buffers> {
        &self.buffers
    }

    /// Counts work outside a render, such as a page export, while the
    /// returned guard lives.
    pub(crate) fn begin(&self) -> impl Drop + '_ {
        Active::new(&self.active)
    }

    fn text_context<'a>(
        &'a self,
        fonts: &'a FontRegistry,
        cancel: &'a CancelToken,
        progress: &'a Progress,
    ) -> TextContext<'a> {
        TextContext {
            fonts,
            runs: &self.runs,
            limits: &self.limits,
            cancel,
            progress,
            hyphenation: None,
        }
    }

    /// Shapes `text` and breaks it into lines, as a text node with `style`.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::FontNotFound`](crate::ErrorCode::FontNotFound) if no font
    /// is registered, [`ErrorCode::InvalidDocument`](crate::ErrorCode::InvalidDocument)
    /// for an invalid style.
    pub fn layout_paragraph(&self, text: &str, style: &ParagraphStyle) -> Result<Paragraph, Error> {
        let cancel = CancelToken::new();
        let fonts = self.fonts();
        Typesetter::new(self.text_context(fonts.registry(), &cancel, &crate::progress::NO_PROGRESS))
            .paragraph(text, style)
    }

    /// Renders an IR document given as UTF-8 JSON (or React markup, see
    /// [`RenderInput::markup`]), with the asset buffers its image nodes
    /// reference, to PDF bytes.
    ///
    /// The same input, assets and fonts always produce the same bytes,
    /// whatever the thread count and the state of the caches. The render
    /// runs on the calling thread and hands independent work to the
    /// engine's pool while it is the only active render. It uses the fonts
    /// available at the start (see [`Engine::fonts`]) or the set provided by
    /// [`RenderInput::with_fonts`].
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] with a stable [`ErrorCode`](crate::ErrorCode) for invalid
    /// input, missing or unsupported fonts, unsupported images, exceeded
    /// limits, a cancelled [`CancelToken`], a document that cannot meet the
    /// standard it asks for (PDF/UA-1) and, in `strict` mode, class, style,
    /// role and alt text problems.
    pub fn render<'a>(&self, input: impl Into<RenderInput<'a>>) -> Result<Vec<u8>, Error> {
        self.render_owned(input.into(), false)
            .map(|output| output.pdf)
    }

    /// Renders like [`Engine::render`] and also returns the page count, the
    /// warnings, such as unknown classes with a "did you mean", and the wrap
    /// diagnostics ("why did this block move?") and raster placement details.
    ///
    /// # Errors
    ///
    /// The same errors as [`Engine::render`].
    pub fn render_detailed<'a>(
        &self,
        input: impl Into<RenderInput<'a>>,
    ) -> Result<RenderOutput, Error> {
        self.render_owned(input.into(), true)
    }

    fn render_owned(
        &self,
        mut input: RenderInput<'_>,
        diagnose_images: bool,
    ) -> Result<RenderOutput, Error> {
        let assets = std::mem::take(&mut input.assets)
            .into_iter()
            .map(Cow::Owned)
            .collect();
        self.render_assets(input, assets, diagnose_images)
    }

    /// Renders `input` with `assets` instead of its own.
    pub(crate) fn render_assets<'a>(
        &self,
        mut input: RenderInput<'a>,
        assets: Vec<Cow<'a, [u8]>>,
        diagnose_images: bool,
    ) -> Result<RenderOutput, Error> {
        let sink = input.progress.take();
        let cancel = input.cancel.clone();
        let progress = Progress::new(sink.as_ref(), cancel.as_ref());
        self.render_input(input, assets, diagnose_images, &progress)
    }

    /// Renders a document with assets borrowed for the duration of this call.
    /// The engine takes ownership only where an asset or cache entry needs it.
    ///
    /// # Errors
    ///
    /// The same errors as [`Engine::render`].
    pub fn render_borrowed_assets<'a>(
        &self,
        document: &'a [u8],
        format: InputFormat,
        channel: Option<DataChannel>,
        assets: &[&'a [u8]],
    ) -> Result<Vec<u8>, Error> {
        let input = RenderInput {
            format,
            channel,
            ..RenderInput::new(document)
        };
        let assets = assets.iter().copied().map(Cow::Borrowed).collect();
        self.render_input(input, assets, false, &crate::progress::NO_PROGRESS)
            .map(|output| output.pdf)
    }

    /// Renders `input` and reports to `progress`, not to the input's sink:
    /// a preview that falls back to a PDF reports both layouts to one.
    pub(crate) fn render_input<'a>(
        &self,
        input: RenderInput<'a>,
        assets: Vec<Cow<'a, [u8]>>,
        diagnose_images: bool,
        progress: &Progress,
    ) -> Result<RenderOutput, Error> {
        self.with_layout(
            input,
            assets,
            Purpose::Pdf,
            progress,
            |mut output, text, parallel, assets, document, mut warnings| {
                warnings.append(&mut output.warnings);
                let page_count = output.page_count();
                let diagnostics = std::mem::take(&mut output.diagnostics);
                let mut image_diagnostics = Vec::new();
                let pdf = write(
                    output,
                    text,
                    parallel,
                    &assets,
                    &WriteDocInfo::from(document),
                    &self.buffers,
                    diagnose_images.then_some(&mut image_diagnostics),
                )?;
                text.progress.done(page_count);
                Ok(RenderOutput {
                    pdf,
                    page_count,
                    warnings,
                    diagnostics,
                    image_diagnostics,
                })
            },
        )
    }

    pub(crate) fn with_layout<'a, T>(
        &self,
        input: RenderInput<'a>,
        assets: Vec<Cow<'a, [u8]>>,
        purpose: Purpose,
        progress: &Progress,
        finish: impl FnOnce(
            Prepared,
            TextContext<'_>,
            Parallel<'_>,
            assets::Assets<'a>,
            crate::ir::Document,
            Vec<Warning>,
        ) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let RenderInput {
            ir,
            format,
            channel,
            cancel,
            fonts,
            ..
        } = input;
        let fonts = match fonts {
            Some(fonts) if fonts.engine() != self.id => {
                return Err(Error::new(
                    ErrorCode::InvalidDocument,
                    "the render's font set belongs to another engine",
                ));
            }
            Some(fonts) => fonts,
            None => self.fonts(),
        };
        let _active = Active::new(&self.active);
        self.buffers.begin_render();
        let cancel = cancel.unwrap_or_default();
        cancel.check()?;
        progress.stage(RenderStage::Read);
        let document = match format {
            InputFormat::Json if channel.is_some() => {
                return Err(Error::new(
                    ErrorCode::InvalidDocument,
                    "the columnar channel of a JSON document belongs into its `channel` field",
                ));
            }
            InputFormat::Json => decode(&ir, &assets, &self.limits)?,
            #[cfg(not(rentnerpdf_layout_viewer))]
            InputFormat::Markup => decode_markup(&ir, channel, &assets, &self.limits)?,
            #[cfg(rentnerpdf_layout_viewer)]
            InputFormat::Markup => {
                return Err(Error::new(
                    ErrorCode::InvalidDocument,
                    "markup input is unsupported in layout preview",
                ));
            }
        };
        drop(ir);
        if purpose == Purpose::Viewer && !document.form_fields.is_empty() {
            return Err(Error::new(
                ErrorCode::UnsupportedLetterhead,
                "form fields are unsupported in layout preview",
            ));
        }
        let hyphenation = document
            .hyphenation
            .as_ref()
            .map(crate::text::HyphenationRules::new)
            .transpose()?;
        #[cfg(not(rentnerpdf_layout_viewer))]
        let tagging_warnings = if purpose == Purpose::Pdf {
            crate::tagging::check(&document, self.strict)?
        } else {
            Vec::new()
        };
        #[cfg(rentnerpdf_layout_viewer)]
        let tagging_warnings = Vec::new();
        cancel.check()?;
        #[cfg(not(target_arch = "wasm32"))]
        let parallel = Parallel::for_engine(self);
        #[cfg(target_arch = "wasm32")]
        let parallel = Parallel::default();
        let (assets, asset_warnings) = assets::load(
            &document,
            assets,
            &assets::LoadContext {
                cache: &self.assets,
                fonts: &fonts,
                runs: &self.runs,
                buffers: &self.buffers,
                limits: &self.limits,
                cancel: &cancel,
                parallel,
                strict: self.strict,
            },
        )?;
        progress.stage(RenderStage::Layout);
        let (styles, mut warnings) = style_document(&document, &self.styles, self.strict)?;
        warnings.extend(tagging_warnings);
        warnings.extend(asset_warnings);
        cancel.check()?;
        let text = TextContext {
            hyphenation: hyphenation.as_ref(),
            ..self.text_context(fonts.registry(), &cancel, progress)
        };
        let output = prepare(&document, styles, text, parallel, &assets, purpose)?;
        if self.strict
            && let Some(missing) = output.warnings.first()
        {
            let mut error = Error::strict(missing.code(), missing.message());
            if let Some(path) = missing.path() {
                error = error.at(path);
            }
            output.paint(text, |_, _| {})?;
            return Err(error);
        }
        finish(output, text, parallel, assets, document, warnings)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use crate::parallel::SHAPING_ITEMS_PER_WORKER;

    use super::{Active, Engine, EngineOptions, Error, NonZeroUsize, Parallel, Threads};

    #[test]
    fn each_dispatch_uses_the_pool_only_when_the_render_is_alone() -> Result<(), Error> {
        let engine = Engine::new(EngineOptions {
            threads: Threads::Count(NonZeroUsize::MIN.saturating_add(1)),
            ..EngineOptions::default()
        })?;
        let parallel = Parallel::for_engine(&engine);
        let _first = Active::new(&engine.active);
        let caller = std::thread::current().id();
        let jobs = std::sync::Arc::new(vec![(); 2]);
        let expensive = || parallel.map_expensive(&jobs, |()| std::thread::current().id());
        let map_items = |items: usize| {
            parallel.map(
                items,
                || vec![std::thread::current().id(); items],
                || |claims| claims.each(|_| std::thread::current().id()),
            )
        };
        let items = 2 * SHAPING_ITEMS_PER_WORKER;
        let map = || map_items(items);

        {
            let _second = Active::new(&engine.active);
            assert!(!parallel.is_enabled());
            assert!(expensive().iter().all(|&thread| thread == caller));
            assert!(map().iter().all(|&thread| thread == caller));
        }

        assert!(parallel.is_enabled());
        assert_eq!(expensive().len(), 2);
        assert_eq!(map().len(), items);
        let below_cutoff = map_items(items - 1);
        assert!(below_cutoff.iter().all(|&thread| thread == caller));

        {
            let _second = Active::new(&engine.active);
            assert!(!parallel.is_enabled());
            assert!(expensive().iter().all(|&thread| thread == caller));
            assert!(map().iter().all(|&thread| thread == caller));
        }

        assert!(parallel.is_enabled());
        assert_eq!(expensive().len(), 2);
        Ok(())
    }
}
