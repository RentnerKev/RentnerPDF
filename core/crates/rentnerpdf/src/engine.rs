//! The engine: registered fonts, limits, the style cache and the asset
//! cache, shared by every render.

use crate::assets::{self, AssetCache};
use crate::decode::{decode, decode_markup};
use crate::diagnostic::WrapDiagnostic;
use crate::error::{Error, ErrorCode};
use crate::ir::DataChannel;
use crate::layout::layout;
use crate::limits::Limits;
use crate::pdf::write;
use crate::style::{StyleSystem, ThemeOptions, style_document};
use crate::text::{FaceInfo, FontOrigin, FontRegistry, Paragraph, ParagraphStyle, Typesetter};
use crate::warning::Warning;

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
    pub limits: Limits,
    /// Turns the warnings `UNKNOWN_CLASS`, `INVALID_VALUE` and
    /// `UNSUPPORTED_CLASS` into [`ErrorCode::UnsupportedClass`](crate::ErrorCode::UnsupportedClass)
    /// errors; `IGNORED_VARIANT` and `NO_EFFECT` stay warnings.
    pub strict: bool,
    pub cache: CacheOptions,
    /// The app theme on top of the built-in Tailwind theme (D-22). Problems
    /// in it never fail [`Engine::new`]; they are [`Engine::theme_warnings`].
    pub theme: ThemeOptions,
}

/// Sizes of the engine-scoped caches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheOptions {
    /// Approximate memory for decoded images by content (D-11), so repeated
    /// renders and repeated assets reuse them; least recently used images
    /// go first. `0` disables the cache. Default: 64 MiB.
    pub max_image_bytes: usize,
}

impl Default for CacheOptions {
    fn default() -> Self {
        Self {
            max_image_bytes: assets::DEFAULT_MAX_BYTES,
        }
    }
}

/// What [`Engine::render`] renders: UTF-8 IR JSON or the React path's
/// [markup](crate::markup), and the asset buffers its nodes reference by
/// index (image nodes' `asset`). Assets travel next to the document, never
/// inside it (D-06).
///
/// ```
/// use rentnerpdf::{InputFormat, RenderInput};
///
/// let json = br#"{"v":0,"pages":[{}]}"#;
/// let plain = RenderInput::from(json);
/// let with_assets = RenderInput::new(json).with_assets(vec![vec![0x89, b'P', b'N', b'G']]);
/// assert_eq!(plain.ir(), with_assets.ir());
///
/// let markup = RenderInput::markup(b"<rpdf-document><rpdf-page></rpdf-page></rpdf-document>");
/// assert_eq!(markup.format(), InputFormat::Markup);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderInput<'a> {
    ir: &'a [u8],
    assets: Vec<Vec<u8>>,
    format: InputFormat,
    channel: Option<DataChannel>,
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
            ir,
            assets: Vec::new(),
            format: InputFormat::Json,
            channel: None,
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

    /// The document bytes: IR JSON or markup, see [`RenderInput::format`].
    #[must_use]
    pub fn ir(&self) -> &[u8] {
        self.ir
    }

    #[must_use]
    pub fn assets(&self) -> &[Vec<u8>] {
        &self.assets
    }

    #[must_use]
    pub fn format(&self) -> InputFormat {
        self.format
    }

    #[must_use]
    pub fn channel(&self) -> Option<DataChannel> {
        self.channel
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
}

/// Renders IR documents to PDF bytes.
///
/// An engine is immutable while rendering, so one instance can serve
/// concurrent renders from several threads.
pub struct Engine {
    fonts: FontRegistry,
    limits: Limits,
    strict: bool,
    styles: StyleSystem,
    theme_warnings: Vec<Warning>,
    assets: AssetCache,
}

impl Engine {
    /// Creates an engine and registers the given fonts.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::UnsupportedFont`](crate::ErrorCode::UnsupportedFont) if a font cannot be parsed.
    pub fn new(options: EngineOptions) -> Result<Self, Error> {
        let (styles, theme_warnings) = StyleSystem::from_options(&options.theme);
        let mut engine = Self {
            fonts: FontRegistry::default(),
            limits: options.limits,
            strict: options.strict,
            styles,
            theme_warnings,
            assets: AssetCache::new(options.cache.max_image_bytes),
        };
        for font in options.fonts {
            engine.register_font(font)?;
        }
        for font in options.default_fonts {
            engine.register_default_font(font)?;
        }
        Ok(engine)
    }

    /// Registers another font; fonts keep their registration order.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::UnsupportedFont`](crate::ErrorCode::UnsupportedFont) if the font cannot be parsed.
    pub fn register_font(&mut self, data: Vec<u8>) -> Result<(), Error> {
        self.fonts.register(data, FontOrigin::User)?;
        self.assets.fonts_changed();
        Ok(())
    }

    /// Registers a default font: it serves its family only while no font
    /// registered with [`Engine::register_font`] defines that family.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::UnsupportedFont`](crate::ErrorCode::UnsupportedFont) if the font cannot be parsed.
    pub fn register_default_font(&mut self, data: Vec<u8>) -> Result<(), Error> {
        self.fonts.register(data, FontOrigin::Default)?;
        self.assets.fonts_changed();
        Ok(())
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
    /// (the order of [`FontId`](crate::text::FontId)).
    pub fn faces(&self) -> impl ExactSizeIterator<Item = &FaceInfo> {
        self.fonts.infos()
    }

    /// Shapes `text` and breaks it into lines, as a text node with `style`.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::FontNotFound`](crate::ErrorCode::FontNotFound) if no font
    /// is registered, [`ErrorCode::InvalidDocument`](crate::ErrorCode::InvalidDocument)
    /// for an invalid style.
    pub fn layout_paragraph(&self, text: &str, style: &ParagraphStyle) -> Result<Paragraph, Error> {
        Typesetter::new(&self.fonts).paragraph(text, style)
    }

    /// Renders an IR document given as UTF-8 JSON (or React markup, see
    /// [`RenderInput::markup`]), with the asset buffers its image nodes
    /// reference, to PDF bytes.
    ///
    /// The same input, assets and fonts always produce the same bytes.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] with a stable [`ErrorCode`](crate::ErrorCode) for invalid
    /// input, missing or unsupported fonts, unsupported images, exceeded
    /// limits and, in `strict` mode, class and style problems.
    pub fn render<'a>(&self, input: impl Into<RenderInput<'a>>) -> Result<Vec<u8>, Error> {
        self.render_detailed(input).map(|output| output.pdf)
    }

    /// Renders like [`Engine::render`] and also returns the page count, the
    /// warnings, such as unknown classes with a "did you mean", and the wrap
    /// diagnostics ("why did this block move?").
    ///
    /// # Errors
    ///
    /// The same errors as [`Engine::render`].
    pub fn render_detailed<'a>(
        &self,
        input: impl Into<RenderInput<'a>>,
    ) -> Result<RenderOutput, Error> {
        let RenderInput {
            ir,
            assets,
            format,
            channel,
        } = input.into();
        let document = match format {
            InputFormat::Json if channel.is_some() => {
                return Err(Error::new(
                    ErrorCode::InvalidDocument,
                    "the columnar channel of a JSON document belongs into its `channel` field",
                ));
            }
            InputFormat::Json => decode(ir, &assets, &self.limits)?,
            InputFormat::Markup => decode_markup(ir, channel, &assets, &self.limits)?,
        };
        let assets = assets::load(&document, assets, &self.assets, &self.fonts, &self.limits)?;
        let (styles, warnings) = style_document(&document, &self.styles, self.strict)?;
        let output = layout(&document, &styles, &self.fonts, &assets, &self.limits)?;
        let page_count = output.display.pages.len();
        let pdf = write(&output.display, &self.fonts, &assets, &document.meta)?;
        Ok(RenderOutput {
            pdf,
            page_count,
            warnings,
            diagnostics: output.diagnostics,
        })
    }
}
