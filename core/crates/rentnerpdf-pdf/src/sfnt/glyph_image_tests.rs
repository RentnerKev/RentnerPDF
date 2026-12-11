#![allow(clippy::unwrap_used, reason = "the licensed test fonts are valid")]

use skrifa::MetadataProvider;
use skrifa::bitmap::{BitmapData, BitmapFormat, Origin};
use skrifa::instance::Size;
use skrifa::raw::TableProvider;

use super::bitmap::BitmapStrikes;
use super::svg::Svg;
use super::{FontRef, GlyphId};

#[test]
fn bitmap_and_svg_glyphs_match_the_reference() {
    let fixtures = [
        include_bytes!("../../../../../fixtures/fonts/NotoEmoji-sbix-Subset.ttf").as_slice(),
        include_bytes!("../../../../../fixtures/fonts/NotoColorEmoji-CBDT-Subset.ttf").as_slice(),
        include_bytes!("../../../../../fixtures/fonts/NotoEmoji-SVG-Subset.ttf").as_slice(),
    ];
    for data in fixtures {
        let expected = skrifa::FontRef::new(data).unwrap();
        let expected_strikes = expected.bitmap_strikes();
        let expected_svg = expected.svg().ok();
        let font = FontRef::new(data).unwrap();
        let strikes = BitmapStrikes::new(&font);
        let svg = Svg::new(&font);
        assert_eq!(strikes.is_some(), expected_strikes.format().is_some());
        assert_eq!(svg.is_some(), expected_svg.is_some());
        assert!(strikes.is_some() || svg.is_some());
        assert_eq!(
            strikes.as_ref().is_some_and(BitmapStrikes::is_sbix),
            expected_strikes.format() == Some(BitmapFormat::Sbix)
        );
        let mut matched = 0;
        for glyph in 0..=font.num_glyphs() {
            let id = GlyphId::new(glyph);
            let expected_id = skrifa::GlyphId::new(glyph);
            let expected_png = expected_strikes
                .glyph_for_size(Size::unscaled(), expected_id)
                .filter(|glyph| matches!(glyph.data, BitmapData::Png(_)));
            let png = strikes.as_ref().and_then(|strikes| strikes.png_glyph(id));
            assert_eq!(
                png.is_some(),
                expected_png.is_some(),
                "bitmap glyph {glyph}"
            );
            if let (Some(png), Some(expected)) = (png, expected_png)
                && let BitmapData::Png(bytes) = expected.data
            {
                assert_eq!(png.data, bytes);
                assert_eq!(
                    png.bottom_left,
                    expected.placement_origin == Origin::BottomLeft
                );
                assert_eq!(
                    (png.bearing_x, png.bearing_y),
                    (expected.bearing_x, expected.bearing_y)
                );
                assert_eq!(
                    (png.inner_bearing_x, png.inner_bearing_y),
                    (expected.inner_bearing_x, expected.inner_bearing_y)
                );
                assert_eq!((png.ppem_x, png.ppem_y), (expected.ppem_x, expected.ppem_y));
                matched += 1;
            }
            let bytes = svg.as_ref().and_then(|svg| svg.glyph_data(id));
            let expected_bytes = expected_svg
                .as_ref()
                .and_then(|svg| svg.glyph_data(expected_id).ok().flatten());
            assert_eq!(bytes, expected_bytes, "SVG glyph {glyph}");
            matched += usize::from(bytes.is_some());
        }
        assert!(matched > 0);
    }
}
