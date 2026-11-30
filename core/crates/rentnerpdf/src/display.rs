//! Display list: positioned drawing operations per page, the boundary between
//! layout and the PDF writer (D-20). Coordinates are points, origin top left.

use crate::text::{FontId, ShapedGlyph};

/// A fill color: gamma-encoded sRGB channels and opacity, each `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fill {
    pub(crate) r: f32,
    pub(crate) g: f32,
    pub(crate) b: f32,
    pub(crate) opacity: f32,
}

pub(crate) struct DisplayList {
    pub(crate) pages: Vec<DisplayPage>,
}

pub(crate) struct DisplayPage {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) items: Vec<DisplayItem>,
}

pub(crate) enum DisplayItem {
    Glyphs(GlyphRun),
    Rect(FilledRect),
}

/// A filled rectangle, for example a page or box background.
pub(crate) struct FilledRect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) fill: Fill,
}

/// Shaped glyphs drawn from `(x, baseline)`; `text` maps them back to Unicode.
pub(crate) struct GlyphRun {
    pub(crate) font: FontId,
    pub(crate) size: f32,
    pub(crate) x: f32,
    pub(crate) baseline: f32,
    pub(crate) fill: Fill,
    pub(crate) text: String,
    pub(crate) glyphs: Vec<ShapedGlyph>,
}
