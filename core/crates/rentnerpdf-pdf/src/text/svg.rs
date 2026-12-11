//! SVG glyphs: the documents of the `SVG` table, drawn by the callback of the settings.

use skrifa::raw::TableProvider;

use super::GlyphId;
use super::font::Font;
use crate::color::rgb;
use crate::surface::Surface;

/// Whether the font has an SVG document for the glyph.
pub(crate) fn has_svg_data(font: &Font, glyph: GlyphId) -> bool {
    let Some(font_ref) = font.font_ref() else {
        return false;
    };
    font_ref.svg().is_ok_and(|table| {
        table
            .glyph_data(glyph.to_skrifa())
            .is_ok_and(|data| data.is_some())
    })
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
    let font_ref = font.font_ref()?;
    let svg_data = font_ref
        .svg()
        .and_then(|table| table.glyph_data(glyph.to_skrifa()))
        .ok()??;
    let upem = font.units_per_em();

    let old_fill = surface.get_fill().cloned();
    let old_stroke = surface.get_stroke().cloned();

    let render = surface.render_svg_glyph_fn();
    let result = render(svg_data, context_color, glyph, (upem, upem), surface);

    surface.set_fill(old_fill);
    surface.set_stroke(old_stroke);
    result
}
