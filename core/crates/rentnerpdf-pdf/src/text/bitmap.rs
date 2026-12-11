//! Bitmap glyphs: the PNG images of the `sbix` and `CBDT`/`EBDT` tables.

use skrifa::MetadataProvider;
use skrifa::bitmap::{BitmapData, BitmapGlyph, Origin};
use skrifa::instance::Size as FontSize;

use super::GlyphId;
use super::font::Font;
use crate::geometry::Size;
use crate::image::Image;
use crate::matrix::Matrix;
use crate::surface::Surface;

/// Whether the font has a PNG bitmap for the glyph; other bitmap formats are not supported.
pub(crate) fn has_bitmap_data(font: &Font, glyph: GlyphId) -> bool {
    let Some(font_ref) = font.font_ref() else {
        return false;
    };
    bitmap_glyph(&font_ref, glyph).is_some_and(|b| matches!(b.data, BitmapData::Png(_)))
}

fn bitmap_glyph<'a>(font_ref: &skrifa::FontRef<'a>, glyph: GlyphId) -> Option<BitmapGlyph<'a>> {
    font_ref
        .bitmap_strikes()
        .glyph_for_size(FontSize::unscaled(), glyph.to_skrifa())
}

/// Draws a bitmap glyph as an image.
pub(crate) fn draw_glyph(font: &Font, glyph: GlyphId, surface: &mut Surface<'_>) -> Option<()> {
    let font_ref = font.font_ref()?;
    let metrics = font_ref.metrics(FontSize::unscaled(), font.location_ref());
    let bitmap_glyph = bitmap_glyph(&font_ref, glyph)?;
    let upem = f32::from(metrics.units_per_em);

    match bitmap_glyph.data {
        BitmapData::Png(data) => {
            let image = Image::from_png(data.to_vec().into(), false).ok()?;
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
            transform = match bitmap_glyph.placement_origin {
                Origin::TopLeft => transform,
                Origin::BottomLeft => {
                    transform.pre_concat(Matrix::from_translate(0.0, -(height as f32)))
                }
            };

            surface.push_matrix(transform);
            surface.draw_image(image, size);
            surface.pop();
            Some(())
        }
        BitmapData::Bgra(_) | BitmapData::Mask(_) => None,
    }
}
