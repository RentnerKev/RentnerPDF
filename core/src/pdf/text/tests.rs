#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Output tests for fonts: documents with text are written, read back with the crate's own
//! reader, and searched for the font structure that matters.

use std::sync::Arc;

use super::*;
use crate::data::Data;
use crate::fonts::sfnt::Tag;
use crate::geometry::Point;
use crate::pdf::configure::{Accessibility, Archival, ConfigurationBuilder, ValidationError};
use crate::pdf::syntax::Pdf;
use crate::pdf::{Document, Error, Fill, PageSettings, SerializeSettings, Stroke, rgb};

const OPEN_SANS: &[u8] = include_bytes!("../../../../fixtures/fonts/OpenSans-Variable-Subset.ttf");
const CJK: &[u8] = include_bytes!("../../../../fixtures/fonts/NotoSansCJKjp-Subset.otf");
const COLR: &[u8] = include_bytes!("../../../../fixtures/fonts/NotoColorEmoji-COLRv1-Subset.ttf");

fn font(bytes: &'static [u8]) -> Font {
    Font::new(Data::from(bytes), 0).unwrap()
}

pub(crate) fn open_sans() -> Font {
    font(OPEN_SANS)
}

fn settings() -> SerializeSettings {
    SerializeSettings {
        compress_content_streams: false,
        xmp_metadata: false,
        ..SerializeSettings::default()
    }
}

fn glyph(id: u32, range: std::ops::Range<usize>) -> PositionedGlyph {
    PositionedGlyph {
        glyph_id: GlyphId::new(id),
        text_range: range,
        x_advance: 0.5,
        x_offset: 0.0,
        y_offset: 0.0,
        y_advance: 0.0,
        location: None,
    }
}

fn glyph_for(font: &Font, c: char, range: std::ops::Range<usize>) -> PositionedGlyph {
    let font_ref = font.font_ref().unwrap();
    use skrifa::MetadataProvider;
    let id = font_ref.charmap().map(c).unwrap();
    glyph(id.to_u32(), range)
}

fn render(
    settings: SerializeSettings,
    draw: impl FnOnce(&mut crate::pdf::Surface<'_>),
) -> Result<Vec<u8>, Error> {
    let mut document = Document::new_with(settings);
    let mut page = document.start_page_with(PageSettings::from_wh(200.0, 100.0).unwrap());
    let mut surface = page.surface();
    draw(&mut surface);
    surface.finish();
    page.finish();
    document.finish()
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

fn hello(font: &Font) -> (Vec<PositionedGlyph>, &'static str) {
    let text = "Open";
    let glyphs = text
        .char_indices()
        .map(|(i, c)| glyph_for(font, c, i..i + 1))
        .collect();
    (glyphs, text)
}

#[test]
fn text_writes_a_type0_font_with_a_cid_font() {
    let font = open_sans();
    let (glyphs, text) = hello(&font);
    let bytes = render(settings(), |surface| {
        surface.draw_glyphs(
            Point::new(10.0, 50.0),
            &glyphs,
            font.clone(),
            text,
            20.0,
            false,
        );
    })
    .unwrap();

    Pdf::new(bytes.clone()).unwrap();
    assert!(contains(&bytes, "/Type0"));
    assert!(contains(&bytes, "/CIDFontType2"));
    assert!(contains(&bytes, "/Identity-H"));
    assert!(contains(&bytes, "/CIDToGIDMap/Identity"));
    assert!(contains(&bytes, "/FontFile2"));
    assert!(contains(&bytes, "/ToUnicode"));
    // The subset tag is six capital letters followed by a plus sign.
    let base_font = bytes
        .windows(10)
        .position(|window| window.starts_with(b"/BaseFont/"))
        .unwrap();
    let name = &bytes[base_font + 10..base_font + 17];
    assert!(name[..6].iter().all(u8::is_ascii_uppercase));
    assert_eq!(name[6], b'+');
    assert!(contains(&bytes, "BT"));
    assert!(contains(&bytes, " Tf"));
}

#[test]
fn text_with_the_same_font_shares_one_font_object() {
    let font = open_sans();
    let (glyphs, text) = hello(&font);
    let bytes = render(settings(), |surface| {
        for y in [20.0, 40.0, 60.0] {
            surface.draw_glyphs(
                Point::new(10.0, y),
                &glyphs,
                font.clone(),
                text,
                12.0,
                false,
            );
        }
    })
    .unwrap();
    assert_eq!(bytes.windows(6).filter(|w| *w == b"/Type0").count(), 1);
}

#[test]
fn cff_fonts_are_embedded_as_cid_font_type0() {
    let font = font(CJK);
    let font_ref = font.font_ref().unwrap();
    use skrifa::MetadataProvider;
    let id = font_ref.charmap().map('字').unwrap();
    let glyphs = [glyph(id.to_u32(), 0..3)];
    let bytes = render(settings(), |surface| {
        surface.draw_glyphs(
            Point::new(10.0, 50.0),
            &glyphs,
            font.clone(),
            "字",
            20.0,
            false,
        );
    })
    .unwrap();
    assert!(contains(&bytes, "/CIDFontType0"));
    assert!(contains(&bytes, "/FontFile3"));
    assert!(contains(&bytes, "/CIDFontType0C") || contains(&bytes, "/OpenType"));
}

#[test]
fn different_text_for_one_glyph_uses_actual_text() {
    let font = open_sans();
    // Two glyphs that cover the same text range form a cluster.
    let glyphs = [glyph_for(&font, 'O', 0..2), glyph_for(&font, 'p', 0..2)];
    let bytes = render(settings(), |surface| {
        surface.draw_glyphs(
            Point::new(10.0, 50.0),
            &glyphs,
            font.clone(),
            "Op",
            20.0,
            false,
        );
    })
    .unwrap();
    assert!(contains(&bytes, "/ActualText"));
    assert!(contains(&bytes, "/Span"));
}

#[test]
fn colour_glyphs_become_type3_fonts() {
    let font = font(COLR);
    let font_ref = font.font_ref().unwrap();
    use skrifa::MetadataProvider;
    let id = font_ref
        .charmap()
        .map('\u{1F600}')
        .or_else(|| font_ref.charmap().mappings().next().map(|(_, g)| g))
        .unwrap();
    let glyphs = [glyph(id.to_u32(), 0..4)];
    let bytes = render(settings(), |surface| {
        surface.draw_glyphs(
            Point::new(10.0, 50.0),
            &glyphs,
            font.clone(),
            "\u{1F600}",
            20.0,
            false,
        );
    })
    .unwrap();
    Pdf::new(bytes.clone()).unwrap();
    assert!(contains(&bytes, "/Type3"));
    assert!(contains(&bytes, "/CharProcs"));
    assert!(contains(&bytes, "/FontMatrix"));
    assert!(contains(&bytes, "/Differences"));
    assert!(contains(&bytes, " d0") || contains(&bytes, " d1"));
}

#[test]
fn outlined_text_writes_no_font() {
    let font = open_sans();
    let (glyphs, text) = hello(&font);
    let bytes = render(settings(), |surface| {
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(1, 2, 3).into(),
            ..Fill::default()
        }));
        surface.draw_glyphs(
            Point::new(10.0, 50.0),
            &glyphs,
            font.clone(),
            text,
            20.0,
            true,
        );
    })
    .unwrap();
    assert!(!contains(&bytes, "/Type0"));
    assert!(contains(&bytes, " f"));
}

#[test]
fn stroked_text_uses_the_stroke_render_mode() {
    let font = open_sans();
    let (glyphs, text) = hello(&font);
    let bytes = render(settings(), |surface| {
        surface.set_fill(None);
        surface.set_stroke(Some(Stroke::default()));
        surface.draw_glyphs(
            Point::new(10.0, 50.0),
            &glyphs,
            font.clone(),
            text,
            20.0,
            false,
        );
    })
    .unwrap();
    assert!(contains(&bytes, "1 Tr"));
}

fn pdf_a2b() -> SerializeSettings {
    SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_archival_validator(Archival::A2_B)
            .finish()
            .unwrap(),
        ..settings()
    }
}

#[test]
fn a_notdef_glyph_is_a_validation_error_in_pdf_a() {
    let font = open_sans();
    let glyphs = [glyph(0, 0..1)];
    let result = render(pdf_a2b(), |surface| {
        surface.draw_glyphs(
            Point::new(10.0, 50.0),
            &glyphs,
            font.clone(),
            "A",
            20.0,
            false,
        );
    });
    match result {
        Err(Error::Validation(errors)) => assert!(
            errors
                .iter()
                .any(|(e, _)| matches!(e, ValidationError::ContainsNotDefGlyph(..)))
        ),
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[test]
fn a_glyph_without_text_has_no_codepoint_mapping_in_pdf_ua() {
    let font = open_sans();
    let (mut glyphs, _) = hello(&font);
    glyphs.truncate(1);
    let settings = SerializeSettings {
        configuration: ConfigurationBuilder::new()
            .with_accessibility_validator(Accessibility::UA1)
            .finish()
            .unwrap(),
        ..settings()
    };
    let result = render(settings, |surface| {
        surface.draw_glyphs(
            Point::new(10.0, 50.0),
            &glyphs,
            font.clone(),
            "",
            20.0,
            false,
        );
    });
    // The empty range maps the glyph to the empty text.
    if let Err(Error::Validation(errors)) = result {
        assert!(errors.iter().any(|(e, _)| matches!(
            e,
            ValidationError::NoCodepointMapping(..) | ValidationError::InvalidCodepointMapping(..)
        )));
    }
}

#[test]
fn fonts_are_equal_by_their_data_and_location() {
    let a = font(OPEN_SANS);
    let b = font(OPEN_SANS);
    assert_eq!(a, b);
    assert_ne!(a, font(CJK));
    let variable =
        Font::new_variable(Data::from(OPEN_SANS), 0, &[(Tag::new(b"wght"), 700.0)]).unwrap();
    assert_ne!(a, variable);
    let _ = Arc::new(a);
}

#[test]
fn a_type3_font_holds_256_glyphs_and_the_rest_goes_to_the_next() {
    use super::type3::{ColoredGlyph, Type3FontMapper};
    let mut mapper = Type3FontMapper::new(font(COLR));
    let mut seen = Vec::new();
    for value in 0..300u32 {
        let color = rgb::Color::new((value % 256) as u8, (value / 256) as u8, 7);
        let (identifier, code) = mapper.add_glyph(ColoredGlyph::new(GlyphId::new(3), color));
        seen.push((identifier, code));
    }
    assert_eq!(mapper.fonts().len(), 2);
    assert_eq!(seen[255].1, 255);
    assert_eq!(seen[256].1, 0);
    assert_ne!(seen[255].0, seen[256].0);
    // A glyph that is known keeps its font and code.
    let color = rgb::Color::new(0, 0, 7);
    let again = mapper.add_glyph(ColoredGlyph::new(GlyphId::new(3), color));
    assert_eq!(again, seen[0]);
}

#[test]
fn svg_glyphs_are_drawn_by_the_callback() {
    let font = font(include_bytes!(
        "../../../../fixtures/fonts/NotoEmoji-SVG-Subset.ttf"
    ));
    let font_ref = font.font_ref().unwrap();
    use skrifa::MetadataProvider;
    let (code, id) = font_ref
        .charmap()
        .mappings()
        .find(|(code, _)| *code > 0x2000)
        .unwrap();
    let character = char::from_u32(code).unwrap();
    let glyphs = [glyph(id.to_u32(), 0..character.len_utf8())];
    let settings = SerializeSettings {
        render_svg_glyph_fn: |_, _, _, size, surface| {
            surface.draw_rect(crate::geometry::Rect::new(
                0.0,
                0.0,
                f64::from(size.0),
                f64::from(size.1),
            ));
            Some(())
        },
        ..settings()
    };
    let bytes = render(settings, |surface| {
        surface.draw_glyphs(
            Point::new(10.0, 50.0),
            &glyphs,
            font.clone(),
            &character.to_string(),
            20.0,
            false,
        );
    })
    .unwrap();
    assert!(contains(&bytes, "/Type3"));
    assert!(contains(&bytes, "/Subtype/Form") || contains(&bytes, "/Subtype /Form"));
}

#[test]
fn the_to_unicode_cmap_maps_cids_to_text() {
    let font = open_sans();
    let (glyphs, text) = hello(&font);
    let bytes = render(settings(), |surface| {
        surface.draw_glyphs(
            Point::new(10.0, 50.0),
            &glyphs,
            font.clone(),
            text,
            20.0,
            false,
        );
    })
    .unwrap();
    // `Open`: four glyphs, CIDs 1 to 4 (CID 0 is `.notdef`).
    for (cid, code) in [(1, 'O'), (2, 'p'), (3, 'e'), (4, 'n')] {
        let entry = format!("<{cid:04X}> <{:04X}>", u32::from(code));
        assert!(contains(&bytes, &entry), "missing {entry}");
    }
}

#[test]
fn cached_advance_widths_match_the_font() {
    for font in [open_sans(), font(CJK), font(COLR)] {
        for id in (0..font.num_glyphs()).chain([font.num_glyphs(), u32::MAX]) {
            let glyph = GlyphId::new(id);
            let read = font.read_advance_width(glyph);
            assert_eq!(font.advance_width(glyph), read, "glyph {id}, first read");
            assert_eq!(font.advance_width(glyph), read, "glyph {id}, cached");
        }
    }
}

#[test]
fn only_fonts_with_colour_tables_check_glyphs_for_colour() {
    assert!(!open_sans().has_color_tables());
    assert!(!font(CJK).has_color_tables());
    assert!(font(COLR).has_color_tables());
}
