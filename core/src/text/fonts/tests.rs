use super::{FontOrigin, FontRegistry};

#[test]
#[allow(clippy::expect_used, reason = "the licensed font fixtures register")]
fn default_face_metadata_matches_the_original_reader() {
    use super::FontStyle;
    use harfrust::font::{attribute::Style, name::NameId};

    let fixtures = [
        include_bytes!("../../../../web/src/fonts/NotoSans-Regular.ttf").as_slice(),
        include_bytes!("../../../../fixtures/fonts/NotoSansCJKjp-Subset.otf").as_slice(),
        include_bytes!("../../../../fixtures/fonts/NotoSansDevanagari-Subset.ttf").as_slice(),
        include_bytes!("../../../../fixtures/fonts/OpenSans-Variable-Subset.ttf").as_slice(),
    ];
    let mut registry = FontRegistry::default();
    for bytes in fixtures {
        let id = registry
            .register(bytes.to_vec(), FontOrigin::User)
            .expect("font fixture");
        let face = registry.face(id).expect("registered face");
        let font = face.reference_font().expect("reference face");
        let attributes = font.default_attributes();
        let style = match attributes.style {
            Style::Normal => FontStyle::Normal,
            Style::Italic => FontStyle::Italic,
            Style::Oblique(_) => FontStyle::Oblique,
        };
        let names = font.names();
        let family = [NameId::TYPOGRAPHIC_FAMILY_NAME, NameId::FAMILY_NAME]
            .into_iter()
            .filter_map(|id| names.get(id)?.english_or_first())
            .map(|name| name.name().to_string())
            .find(|name| !name.trim().is_empty())
            .unwrap_or_default();
        let metrics = font.metrics();
        let advance = f32::from(metrics.units_per_em);
        let selected_line = if metrics.use_typo_metrics {
            metrics.typo_line.or(metrics.hhea_line)
        } else {
            metrics.hhea_line.or(metrics.typo_line)
        };
        let (ascent, descent) = selected_line.map_or((0.8, 0.2), |line| {
            (
                line.ascender.to_f32() / advance,
                line.descender.to_f32().abs() / advance,
            )
        });
        let decoration = |line: harfrust::font::metrics::Decoration| {
            let thickness = line.thickness.to_f64() as f32 / advance;
            (thickness > 0.0).then_some((line.position.to_f64() as f32 / advance, thickness))
        };
        let style_metrics = font.style_metrics();
        assert_eq!(face.info.family(), family);
        assert_eq!(face.info.style(), style);
        assert_eq!(
            face.info.weight(),
            attributes.weight.value().clamp(1.0, 1000.0) as u16
        );
        assert_eq!(face.info.stretch(), attributes.width.percentage());
        assert_eq!(face.units_per_em, advance);
        assert_eq!((face.ascent, face.descent), (ascent, descent));
        assert_eq!(face.underline, style_metrics.underline.and_then(decoration));
        assert_eq!(
            face.strikeout,
            style_metrics.strike_through.and_then(decoration)
        );
    }
}

#[test]
#[allow(clippy::expect_used, reason = "the licensed variable font shapes")]
fn variable_font_bytes_are_released_when_the_engine_drops() {
    use crate::text::ParagraphStyle;
    use crate::{Engine, EngineOptions};
    use std::sync::Arc;

    let engine = Engine::new(EngineOptions {
        fonts: vec![
            include_bytes!("../../../../fixtures/fonts/OpenSans-Variable-Subset.ttf").to_vec(),
        ],
        ..EngineOptions::default()
    })
    .expect("engine");
    let fonts = engine.fonts();
    let face = fonts
        .registry()
        .face(super::FontId(0))
        .expect("registered variable face");
    let source = Arc::downgrade(&face.data);
    engine
        .layout_paragraph(
            "office",
            &ParagraphStyle {
                font_weight: 700,
                ..ParagraphStyle::default()
            },
        )
        .expect("variable shaping");
    drop(fonts);
    drop(engine);
    assert!(source.upgrade().is_none());
}

#[test]
#[allow(clippy::expect_used, reason = "both font fixtures register")]
fn coverage_matches_the_original_character_map() {
    let fixtures = [
        include_bytes!("../../../../web/src/fonts/NotoSans-Regular.ttf").as_slice(),
        include_bytes!("../../../../fixtures/fonts/NotoSansDevanagari-Subset.ttf").as_slice(),
        include_bytes!("../../../../fixtures/fonts/NotoSansCJKjp-Subset.otf").as_slice(),
        include_bytes!("../../../../fixtures/fonts/NotoColorEmoji-CBDT-Subset.ttf").as_slice(),
    ];
    let mut registry = FontRegistry::default();
    for bytes in fixtures {
        let id = registry
            .register(bytes.to_vec(), FontOrigin::User)
            .expect("licensed font fixture");
        let face = registry.face(id).expect("newly registered face");
        let reference = face.reference_font().expect("reference face");
        let original = reference.charmap();
        for byte in 0..=u8::MAX {
            let c = char::from(byte);
            assert_eq!(
                face.covers_char(c),
                original.map_unicode(c).is_some(),
                "{c:?}"
            );
        }
        for (code, glyph) in original.unicodes() {
            if let Some(character) = char::from_u32(code) {
                assert_eq!(
                    face.glyph_for(character).map(|id| id.to_u32()),
                    Some(glyph.to_u32())
                );
            }
        }
        for (code, selector, glyph) in original.unicode_variants() {
            if let (Some(character), Some(selector)) =
                (char::from_u32(code), char::from_u32(selector))
            {
                assert_eq!(
                    face.charmap
                        .map_variant(character, selector)
                        .map(|id| id.to_u32()),
                    Some(glyph.to_u32())
                );
            }
        }
    }
}
