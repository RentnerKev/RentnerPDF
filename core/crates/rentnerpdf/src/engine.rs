//! The engine: registered fonts, limits and the style cache, shared by every render.

use crate::decode::decode;
use crate::error::Error;
use crate::layout::layout;
use crate::limits::Limits;
use crate::pdf::write;
use crate::style::{StyleSystem, style_document};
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
}

impl Engine {
    /// Creates an engine and registers the given fonts.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::UnsupportedFont`](crate::ErrorCode::UnsupportedFont) if a font cannot be parsed.
    pub fn new(options: EngineOptions) -> Result<Self, Error> {
        let mut engine = Self {
            fonts: FontRegistry::default(),
            limits: options.limits,
            strict: options.strict,
            styles: StyleSystem::new(),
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
        self.fonts.register(data, FontOrigin::User).map(|_| ())
    }

    /// Registers a default font: it serves its family only while no font
    /// registered with [`Engine::register_font`] defines that family.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::UnsupportedFont`](crate::ErrorCode::UnsupportedFont) if the font cannot be parsed.
    pub fn register_default_font(&mut self, data: Vec<u8>) -> Result<(), Error> {
        self.fonts.register(data, FontOrigin::Default).map(|_| ())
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

    /// Renders an IR document given as UTF-8 JSON to PDF bytes.
    ///
    /// The same input and fonts always produce the same bytes.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] with a stable [`ErrorCode`](crate::ErrorCode) for invalid
    /// input, missing or unsupported fonts, exceeded limits and, in `strict`
    /// mode, class and style problems.
    pub fn render(&self, input: &[u8]) -> Result<Vec<u8>, Error> {
        self.render_detailed(input).map(|output| output.pdf)
    }

    /// Renders like [`Engine::render`] and also returns the page count and
    /// the warnings, such as unknown classes with a "did you mean".
    ///
    /// # Errors
    ///
    /// The same errors as [`Engine::render`].
    pub fn render_detailed(&self, input: &[u8]) -> Result<RenderOutput, Error> {
        let document = decode(input, &self.limits)?;
        let (styles, warnings) = style_document(&document, &self.styles, self.strict)?;
        let display = layout(&document, &styles, &self.fonts, &self.limits)?.display;
        let page_count = display.pages.len();
        let pdf = write(&display, &self.fonts, &document.meta)?;
        Ok(RenderOutput {
            pdf,
            page_count,
            warnings,
        })
    }
}
