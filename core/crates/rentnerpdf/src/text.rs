//! Text pipeline (D-04): white space, analysis, font fallback, shaping and
//! line breaking into a RentnerPDF-owned paragraph model.
//!
//! A paragraph passes these stages, each in its own child module:
//!
//! 1. `white_space`: CSS `white-space: pre-line` (collapsible spaces, `\n`
//!    as forced break).
//! 2. `analysis`: grapheme clusters and line break opportunities
//!    (`icu_segmenter`), scripts (`icu_properties`) and bidi levels
//!    (`unicode-bidi`).
//! 3. `shaping`: itemization into runs of one bidi level, script and font,
//!    font fallback per grapheme and shaping with harfrust.
//! 4. `breaking` and `lines`: greedy line breaking, visual reordering per
//!    line (UAX #9 L2), alignment and CSS line boxes with half-leading.
//!
//! The public items describe a laid-out [`Paragraph`]; they let callers
//! measure text and inspect line breaks. Like the IR they may change before
//! 1.0.

mod analysis;
mod breaking;
mod fonts;
mod lines;
mod model;
mod paint;
mod shaping;
mod style;
mod white_space;

pub use fonts::{FaceInfo, FontId};
pub use model::{Cluster, Glyph, Line, LineFragment, Paragraph, Run};
pub use style::{FontStyle, LineHeight, ParagraphStyle, TextAlign, TextDirection};

pub(crate) use fonts::{FontOrigin, FontRegistry};
pub(crate) use model::{LineLayout, ShapedText};
pub(crate) use paint::ShapedGlyph;

use crate::error::{Error, ErrorCode};
use shaping::Shaper;

/// Lays out paragraphs with the registered fonts. One typesetter serves one
/// render, so its shape plans and scratch buffers are reused across all text
/// nodes of a document.
pub(crate) struct Typesetter<'a> {
    fonts: &'a FontRegistry,
    shaper: Shaper,
}

impl<'a> Typesetter<'a> {
    pub(crate) fn new(fonts: &'a FontRegistry) -> Self {
        Self {
            fonts,
            shaper: Shaper::default(),
        }
    }

    /// Shapes `text` and breaks it into lines of at most `style.max_width`.
    pub(crate) fn paragraph(
        &mut self,
        text: &str,
        style: &ParagraphStyle,
    ) -> Result<Paragraph, Error> {
        let shaped = self.shape(text, style)?;
        let layout = shaped.lines(style);
        Ok(Paragraph::new(shaped.paragraph, layout))
    }

    /// Shapes `text` once; [`ShapedText::lines`] breaks it at any width.
    /// `style.max_width` does not matter here.
    pub(crate) fn shape(
        &mut self,
        text: &str,
        style: &ParagraphStyle,
    ) -> Result<ShapedText, Error> {
        style.validate()?;
        let text = white_space::collapse(text);
        let chain = self.fonts.font_chain(style);
        let Some(&primary) = chain.first() else {
            if text.is_empty() {
                return Ok(ShapedText::default());
            }
            return Err(Error::new(
                ErrorCode::FontNotFound,
                "no font is registered; pass font files to the engine",
            ));
        };
        let paragraph = self.shaper.shape(self.fonts, text, &chain, style)?;
        let face = self
            .fonts
            .face(primary)
            .ok_or_else(|| Error::new(ErrorCode::Internal, "selected font is missing"))?;
        Ok(ShapedText {
            paragraph,
            strut_ascent: face.ascent,
            strut_descent: face.descent,
        })
    }
}

impl ShapedText {
    /// The lines at `style.max_width`, aligned by `style.text_align`.
    pub(crate) fn lines(&self, style: &ParagraphStyle) -> LineLayout {
        lines::lay_out(self, style, style.max_width)
    }

    /// The lines at `max_width` instead of `style.max_width`.
    pub(crate) fn lines_at(&self, style: &ParagraphStyle, max_width: f32) -> LineLayout {
        lines::lay_out(self, style, max_width)
    }

    /// Width of the widest unbreakable segment: the CSS min-content width.
    pub(crate) fn min_content_width(&self) -> f32 {
        lines::widest_line(self, 0.0)
    }
}
