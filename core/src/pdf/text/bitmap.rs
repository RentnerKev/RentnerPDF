//! Bitmap glyphs: the PNG images of the `sbix` and `CBDT`/`EBDT` tables.

use super::GlyphId;
use super::font::Font;
use crate::fonts::sfnt::bitmap::{BitmapStrikes, PngGlyph};
use crate::geometry::Size;
use crate::geometry::matrix::Matrix;
use crate::pdf::image::Image;
use crate::pdf::surface::Surface;

/// Whether the font has a PNG bitmap for the glyph; other bitmap formats are not supported.
pub(crate) fn has_bitmap_data(font: &Font, glyph: GlyphId) -> bool {
    bitmap_glyph(font, glyph).is_some()
}

fn bitmap_glyph(font: &Font, glyph: GlyphId) -> Option<PngGlyph<'_>> {
    BitmapStrikes::new(&font.tables()?)?.png_glyph(glyph)
}

/// Draws a bitmap glyph as an image.
pub(crate) fn draw_glyph(font: &Font, glyph: GlyphId, surface: &mut Surface<'_>) -> Option<()> {
    let bitmap_glyph = bitmap_glyph(font, glyph)?;
    let upem = font.units_per_em();
    let image = Image::from_png(bitmap_glyph.data.to_vec().into(), false).ok()?;
    let (width, height) = image.size();
    let size = Size::new(f64::from(width as f32), f64::from(height as f32));

    let outer_bearing = if font.is_apple_color_emoji() {
        (0.0, upem / 8.0)
    } else {
        (bitmap_glyph.bearing_x, -bitmap_glyph.bearing_y)
    };
    let mut transform = Matrix::from_translate(outer_bearing.0, outer_bearing.1)
        .pre_concat(Matrix::from_scale(
            upem / bitmap_glyph.ppem_x,
            upem / bitmap_glyph.ppem_y,
        ))
        .pre_concat(Matrix::from_translate(
            bitmap_glyph.inner_bearing_x,
            -bitmap_glyph.inner_bearing_y,
        ));
    if bitmap_glyph.bottom_left {
        transform = transform.pre_concat(Matrix::from_translate(0.0, -(height as f32)));
    }

    surface.push_matrix(transform);
    surface.draw_image(image, size);
    surface.pop();
    Some(())
}
