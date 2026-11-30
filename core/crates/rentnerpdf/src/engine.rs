//! The engine: registered fonts and limits, shared by every render.

use crate::decode::decode;
use crate::error::Error;
use crate::layout::layout;
use crate::limits::Limits;
use crate::pdf::write;
use crate::text::FontRegistry;

/// Options for [`Engine::new`].
#[derive(Debug, Clone, Default)]
pub struct EngineOptions {
    /// TrueType or OpenType font files; the first one is the default font.
    pub fonts: Vec<Vec<u8>>,
    pub limits: Limits,
}

/// Renders IR documents to PDF bytes.
///
/// An engine is immutable while rendering, so one instance can serve
/// concurrent renders from several threads.
pub struct Engine {
    fonts: FontRegistry,
    limits: Limits,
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
        };
        for font in options.fonts {
            engine.register_font(font)?;
        }
        Ok(engine)
    }

    /// Registers another font; fonts keep their registration order.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::UnsupportedFont`](crate::ErrorCode::UnsupportedFont) if the font cannot be parsed.
    pub fn register_font(&mut self, data: Vec<u8>) -> Result<(), Error> {
        self.fonts.register(data).map(|_| ())
    }

    /// Renders an IR document given as UTF-8 JSON to PDF bytes.
    ///
    /// The same input and fonts always produce the same bytes.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] with a stable [`ErrorCode`](crate::ErrorCode) for invalid
    /// input, missing or unsupported fonts and exceeded limits.
    pub fn render(&self, input: &[u8]) -> Result<Vec<u8>, Error> {
        let document = decode(input, &self.limits)?;
        let display = layout(&document, &self.fonts, &self.limits)?;
        write(&display, &self.fonts, &document.meta)
    }
}
