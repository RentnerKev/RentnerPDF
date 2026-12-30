//! The engine: registered fonts, limits, the engine-scoped caches (parsed
//! class strings, shaped runs, decoded images) and, natively, its threads,
//! shared by every render.

mod fonts;
mod input;
mod options;

use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

pub use fonts::FontSet;
pub use input::{InputFormat, RenderInput, RenderOutput};
pub use options::{CacheOptions, EngineOptions, EngineStats, Threads};

use crate::assets::{self, AssetCache};
use crate::buffers::Buffers;
use crate::cancel::CancelToken;
use crate::decode::decode;
#[cfg(not(rentnerpdf_layout_viewer))]
use crate::decode::decode_markup;
use crate::error::{Error, ErrorCode};
use crate::ir::DataChannel;
use crate::layout::{Prepared, Purpose, prepare};
use crate::limits::Limits;
use crate::output::{WriteDocInfo, write};
use crate::parallel::Parallel;
#[cfg(not(target_arch = "wasm32"))]
use crate::parallel::WorkPool;
use crate::progress::{Progress, RenderStage};
use crate::style::{StyleSystem, style_document};
use crate::text::{
    FaceInfo, FontOrigin, FontRegistry, Paragraph, ParagraphStyle, RunCache, TextContext,
    Typesetter,
};
use crate::warning::Warning;
#[cfg(not(target_arch = "wasm32"))]
use crate::workers::Workers;

/// Gives every engine an id, so a [`FontSet`] cannot reach another engine.
static NEXT_ENGINE: AtomicU64 = AtomicU64::new(1);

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
            let font = fonts::unpack(&options.limits, font, registry.infos().len())?;
            registry.register(font, origin)?;
            generation += 1;
        }
        registry.keep_default_family();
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
    /// of a family registered before adds a face or characters to it, and a
    /// family the default fonts define is replaced by the new one.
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
        let data = fonts::unpack(&self.limits, data, current.faces().len())?;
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
    /// `diagnose_images` fills [`RenderOutput::image_diagnostics`].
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
        diagnose_images: bool,
    ) -> Result<RenderOutput, Error> {
        let input = RenderInput {
            format,
            channel,
            ..RenderInput::new(document)
        };
        let assets = assets.iter().copied().map(Cow::Borrowed).collect();
        self.render_input(
            input,
            assets,
            diagnose_images,
            &crate::progress::NO_PROGRESS,
        )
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
            |mut output, text, parallel, assets, document, warnings| {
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
            is_preview,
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
        let mut document = match format {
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
        if is_preview && document.shows_layout() {
            document.drop_standards();
        }
        if purpose == Purpose::Pdf {
            crate::standard::check_frames(&document)?;
        }
        if purpose == Purpose::Viewer && crate::forms::first_field(&document).is_some() {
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
        let mut output = prepare(&document, styles, text, parallel, &assets, purpose)?;
        if self.strict
            && let Some(missing) = output
                .warnings
                .iter()
                .find(|warning| warning.code().is_strict_error())
        {
            let mut error = Error::strict(missing.code(), missing.message());
            if let Some(path) = missing.path() {
                error = error.at(path);
            }
            output.paint(text, |_, _| {})?;
            return Err(error);
        }
        if let Some(view) = &document.initial_view
            && let Err(error) = crate::view::check_page(view, output.page_count())
        {
            output.paint(text, |_, _| {})?;
            return Err(error);
        }
        warnings.append(&mut output.warnings);
        finish(output, text, parallel, assets, document, warnings)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
