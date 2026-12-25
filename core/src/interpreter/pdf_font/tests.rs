use super::{BfString, FallbackFontQuery, StandardFont, glyph_name_to_unicode, stretch_factor};
use crate::interpreter::syntax::object::{Dict, FromBytes};

fn query(dict: &[u8]) -> FallbackFontQuery {
    FallbackFontQuery::new(&Dict::from_bytes(dict).expect("valid dictionary"))
}

#[test]
fn fallback_queries_read_the_font_descriptor() {
    let plain = query(
        b"<< /BaseFont /ABCDEF+Mono /FontDescriptor << /FontName /ABCDEF+MonoFont \
              /Flags 1 /FontWeight 400 >> >>",
    );
    assert_eq!(plain.post_script_name.as_deref(), Some("Mono"));
    assert_eq!(plain.font_name.as_deref(), Some("MonoFont"));
    assert!(plain.is_fixed_pitch && !plain.is_bold);
    assert!(matches!(plain.pick_standard_font(), StandardFont::Courier));

    // Bold from the force-bold flag or the weight, even when the name does not say so.
    let force_bold = query(b"<< /BaseFont /Serif /FontDescriptor << /Flags 262146 >> >>");
    assert!(force_bold.is_bold && force_bold.is_serif);
    assert!(matches!(
        force_bold.pick_standard_font(),
        StandardFont::TimesBold
    ));
    let heavy = query(b"<< /BaseFont /Sans /FontDescriptor << /FontWeight 700 >> >>");
    assert!(heavy.is_bold);
    assert!(matches!(
        heavy.pick_standard_font(),
        StandardFont::HelveticaBold
    ));

    // Without a descriptor only the PostScript name tells.
    let named = query(b"<< /BaseFont /Sans-BoldItalic /FontName /Ignored >>");
    assert_eq!(named.font_name, None);
    assert!(named.is_bold && named.is_italic && !named.is_fixed_pitch);
}

#[test]
fn stretch_factors_stay_finite() {
    assert_eq!(stretch_factor(500.0, 250.0), 2.0);
    assert_eq!(stretch_factor(500.0, 500.0), 1.0);
    assert_eq!(stretch_factor(500.0, 0.0), 1.0);
    assert_eq!(stretch_factor(f32::MAX, 0.5), 1.0);
    assert_eq!(stretch_factor(f32::NAN, 500.0), 1.0);
}

fn map(name: &str) -> Option<String> {
    glyph_name_to_unicode(name, false).map(|unicode| match unicode {
        BfString::Char(c) => c.to_string(),
        BfString::String(s) => s,
    })
}

#[test]
fn agl_specification_examples() {
    assert_eq!(map("Lcommaaccent").as_deref(), Some("\u{013B}"));
    assert_eq!(map("uni20AC0308").as_deref(), Some("\u{20AC}\u{0308}"));
    assert_eq!(map("u1040C").as_deref(), Some("\u{1040C}"));
    assert_eq!(map("uniD801DC0C"), None);
    assert_eq!(map("uni20ac"), None);
    assert_eq!(
        map("Lcommaaccent_uni20AC0308_u1040C.alternate").as_deref(),
        Some("\u{013B}\u{20AC}\u{0308}\u{1040C}")
    );
    assert_eq!(map("foo"), None);
    assert_eq!(map(".notdef"), None);
}

#[test]
fn components() {
    assert_eq!(map("dalethatafpatah").as_deref(), Some("\u{05D3}\u{05B2}"));
    assert_eq!(map("hyphen.case").as_deref(), Some("-"));
    assert_eq!(map("f_f_l").as_deref(), Some("ffl"));
    assert_eq!(map("f_g102").as_deref(), Some("f"));
    assert_eq!(map("uni000A0020").as_deref(), Some("\n "));
    assert_eq!(map("u41"), None);
    assert_eq!(map("u110000"), None);
}
