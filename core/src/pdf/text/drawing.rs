//! Drawing a glyph on a surface: as a colour glyph (`COLR`, `SVG` or bitmap, in that order
//! of preference) or as an outline.

use super::font::Font;
use super::{GlyphId, bitmap, colr, outline, svg};
use crate::geometry::matrix::Matrix;
use crate::pdf::color::rgb;
use crate::pdf::surface::Surface;

/// Draws a colour glyph. `COLR` is preferred to `SVG`: for Noto Color Emoji the SVG glyphs
/// are slow to draw when there are many. If `None` is returned, nothing was drawn.
pub(crate) fn draw_color_glyph(
    font: &Font,
    context_color: rgb::Color,
    glyph: GlyphId,
    base_transform: Matrix,
    surface: &mut Surface<'_>,
) -> Option<()> {
    surface.push_matrix(base_transform);
    surface.push_matrix(Matrix::from_scale(1.0, -1.0));

    let drawn = colr::draw_glyph(font, context_color, glyph, surface)
        .or_else(|| svg::draw_glyph(font, context_color, glyph, surface))
        .or_else(|| bitmap::draw_glyph(font, glyph, surface));

    surface.pop();
    surface.pop();
    drawn
}

/// Whether the glyph is drawn from its outline, so that it can be part of a CID font: the
/// font has outlines and no colour glyph for it.
pub(crate) fn should_outline(font: &Font, glyph: GlyphId) -> bool {
    // Only the base outline tables are embedded in CID font subsets.
    if !font.font_info().can_be_cid_font() || font.has_varc_glyph(glyph) {
        return false;
    }
    !has_color_glyph(font, glyph)
}

pub(crate) fn has_color_glyph(font: &Font, glyph: GlyphId) -> bool {
    font.has_color_tables()
        && (svg::has_svg_data(font, glyph)
            || colr::has_colr_data(font, glyph)
            || bitmap::has_bitmap_data(font, glyph))
}

/// Draws a colour glyph or an outline glyph.
pub(crate) fn draw_glyph(
    font: &Font,
    context_color: rgb::Color,
    glyph: GlyphId,
    base_transform: Matrix,
    surface: &mut Surface<'_>,
) -> Option<()> {
    draw_color_glyph(font, context_color, glyph, base_transform, surface)
        .or_else(|| outline::draw_glyph(font, glyph, base_transform, surface))
}
