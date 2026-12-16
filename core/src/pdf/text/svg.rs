//! SVG glyphs: the documents of the `SVG` table, drawn by the callback of the settings.

use super::GlyphId;
use super::font::Font;
use crate::fonts::sfnt::svg::Svg;
use crate::pdf::color::rgb;
use crate::pdf::surface::Surface;

/// Whether the font has an SVG document for the glyph.
pub(crate) fn has_svg_data(font: &Font, glyph: GlyphId) -> bool {
    font.tables()
        .and_then(|font| Svg::new(&font)?.glyph_data(glyph))
        .is_some()
}

/// The SVG document of a glyph, if the font has one.
#[cfg(feature = "live-preview")]
pub(crate) fn document(font: &Font, glyph: GlyphId) -> Option<&[u8]> {
    Svg::new(&font.tables()?)?.glyph_data(glyph)
}

/// Draws an SVG glyph with `SerializeSettings::render_svg_glyph_fn`. The callback gets the
/// document of the glyph, the colour of the current paint, the glyph, the size of the em
/// square and the surface; it returns `None` if it cannot draw the glyph.
pub(crate) fn draw_glyph(
    font: &Font,
    context_color: rgb::Color,
    glyph: GlyphId,
    surface: &mut Surface<'_>,
) -> Option<()> {
    let svg_data = Svg::new(&font.tables()?)?.glyph_data(glyph)?;
    let upem = font.units_per_em();

    let old_fill = surface.get_fill().cloned();
    let old_stroke = surface.get_stroke().cloned();

    let render = surface.render_svg_glyph_fn();
    let result = render(svg_data, context_color, glyph, (upem, upem), surface);

    surface.set_fill(old_fill);
    surface.set_stroke(old_stroke);
    result
}
