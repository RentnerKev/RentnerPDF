//! Font fallback with color emoji fonts, missing characters and variable
//! font instances.

use rentnerpdf::text::{FontStyle, FontVariation, Paragraph, ParagraphStyle};
use rentnerpdf::{Engine, EngineOptions, ErrorCode, FontFallbackRule};

use crate::common::{
    assert_error, cjk_engine, color_fallback_engine, engine_with, fixture, noto_sans,
    script_fallback_options,
};
use crate::fonts::noto_sans_for;

const COLR: &str = "fonts/NotoColorEmoji-COLRv1-Subset.ttf";
const CBDT: &str = "fonts/NotoColorEmoji-CBDT-Subset.ttf";
const VARIABLE: &str = "fonts/OpenSans-Variable-Subset.ttf";

/// Noto Sans (0) and the COLRv1 emoji subset (1).
fn emoji_engine() -> Engine {
    engine_with(
        vec![noto_sans("NotoSans-Regular.ttf"), fixture(COLR)],
        Vec::new(),
    )
}

fn layout(engine: &Engine, text: &str, style: &ParagraphStyle) -> Paragraph {
    engine.layout_paragraph(text, style).expect("layout")
}

/// Registration index of the font of the cluster starting at byte `offset`.
fn font_at(paragraph: &Paragraph, offset: usize) -> usize {
    let cluster = paragraph
        .clusters()
        .iter()
        .find(|cluster| cluster.text().start == offset)
        .expect("cluster");
    paragraph.runs()[cluster.run()].font().index()
}

#[test]
fn faces_report_color_and_variation_tables() {
    let engine = engine_with(
        vec![
            noto_sans("NotoSans-Regular.ttf"),
            fixture(COLR),
            fixture(CBDT),
            fixture(VARIABLE),
        ],
        Vec::new(),
    );
    let faces = engine.faces();
    let color: Vec<bool> = faces.iter().map(|face| face.is_color()).collect();
    let variable: Vec<bool> = faces.iter().map(|face| face.is_variable()).collect();
    assert_eq!(color, [false, true, true, false]);
    assert_eq!(variable, [false, false, false, true]);
    assert_eq!(faces[3].family(), "Open Sans");
    assert_eq!(faces[3].weight(), 400);
    assert!((faces[3].stretch() - 100.0).abs() < 1e-3);
}

#[test]
fn emoji_sequences_are_single_clusters_in_the_color_font() {
    let engine = emoji_engine();
    let style = ParagraphStyle::default();
    for sequence in [
        "👨\u{200d}👩\u{200d}👧\u{200d}👦",
        "👩\u{200d}💻",
        "👍🏽",
        "🇩🇪",
        "1\u{fe0f}\u{20e3}",
        "❤\u{fe0f}",
    ] {
        let paragraph = layout(&engine, sequence, &style);
        assert_eq!(paragraph.clusters().len(), 1, "{sequence:?}: one cluster");
        assert_eq!(font_at(&paragraph, 0), 1, "{sequence:?}: the color font");
        assert_eq!(paragraph.glyphs().len(), 1, "{sequence:?}: one color glyph");
        assert!(paragraph.missing_characters().is_empty());
    }
}

#[test]
fn text_presentation_prefers_fonts_without_color_glyphs() {
    let engine = emoji_engine();
    // The emoji font comes first in the stack and covers the digit, but a
    // digit is text: Noto Sans draws it. As a keycap it is an emoji.
    let style = ParagraphStyle {
        font_family: vec!["Noto Color Emoji".to_owned(), "Noto Sans".to_owned()],
        ..ParagraphStyle::default()
    };
    let ascii = layout(&engine, "1", &style);
    assert_eq!(font_at(&ascii, 0), 0);
    let text = "1 1\u{fe0f}\u{20e3}";
    let paragraph = layout(&engine, text, &style);
    assert_eq!(font_at(&paragraph, 0), 0);
    assert_eq!(font_at(&paragraph, 2), 1);
    // U+FE0E asks for text presentation; no text font has the emoji, so the
    // color font still draws it rather than leaving it empty.
    let paragraph = layout(&engine, "😀\u{fe0e}", &ParagraphStyle::default());
    assert_eq!(font_at(&paragraph, 0), 1);
}

#[test]
fn emoji_inside_right_to_left_text_keep_their_place() {
    let engine = engine_with(
        vec![
            noto_sans("NotoSans-Regular.ttf"),
            fixture("fonts/NotoSansHebrew-Regular.ttf"),
            fixture(COLR),
        ],
        Vec::new(),
    );
    let text = "שלום 🎉 עולם";
    let paragraph = layout(&engine, text, &ParagraphStyle::default());
    assert!(paragraph.lines()[0].is_rtl());
    let emoji = text.find('🎉').expect("emoji");
    assert_eq!(font_at(&paragraph, emoji), 2);
    assert!(paragraph.missing_characters().is_empty());
}

#[test]
fn sbix_can_fall_back_past_svg_only_color_fonts() {
    let engine = color_fallback_engine();
    assert!(engine.faces()[1].is_color());
    assert!(engine.faces()[2].is_color());
    let paragraph = layout(&engine, "Launch 🚀", &ParagraphStyle::default());
    assert_eq!(font_at(&paragraph, 0), 0);
    assert_eq!(font_at(&paragraph, "Launch ".len()), 2);
    assert!(paragraph.missing_characters().is_empty());
}

#[test]
fn characters_no_font_covers_are_reported() {
    let engine = engine_with(vec![noto_sans("NotoSans-Regular.ttf")], Vec::new());
    let paragraph = layout(&engine, "Hallo 日本 日", &ParagraphStyle::default());
    assert_eq!(paragraph.missing_characters(), ['日', '本']);
    assert!(
        layout(&engine, "Hallo", &ParagraphStyle::default())
            .missing_characters()
            .is_empty()
    );
}

#[test]
fn cjk_variation_sequences_prefer_a_font_with_the_requested_mapping() {
    let engine = cjk_engine();
    let style = ParagraphStyle::default();
    for (selector, font) in [
        ("", 0),
        ("\u{e0100}", 1),
        ("\u{e0101}", 1),
        ("\u{e01ef}", 0),
    ] {
        let text = format!("邊{selector}");
        let paragraph = layout(&engine, &text, &style);
        assert_eq!(font_at(&paragraph, 0), font, "{selector:?}");
        assert_eq!(paragraph.clusters().len(), 1);
        assert!(paragraph.missing_characters().is_empty());
    }
    let default = layout(&engine, "邊\u{e0100}", &style);
    let alternate = layout(&engine, "邊\u{e0101}", &style);
    assert_ne!(default.glyphs()[0].id(), alternate.glyphs()[0].id());
}

#[test]
fn cjk_language_changes_glyphs_in_the_selected_font() {
    let engine = engine_with(vec![fixture("fonts/NotoSansCJKsc-Subset.otf")], Vec::new());
    let glyphs = |language: &str| {
        let style = ParagraphStyle {
            language: Some(language.to_owned()),
            ..ParagraphStyle::default()
        };
        let paragraph = layout(&engine, "骨漢字", &style);
        assert!(paragraph.missing_characters().is_empty());
        assert_eq!(font_at(&paragraph, 0), 0);
        paragraph
            .glyphs()
            .iter()
            .map(|glyph| glyph.id())
            .collect::<Vec<_>>()
    };
    assert_ne!(glyphs("zh-Hans"), glyphs("ja"));
}

#[test]
fn script_fallback_respects_language_specificity_and_the_explicit_stack() {
    let mut options = script_fallback_options();
    // The regional rule comes after `ja` in configuration order.
    options.font_fallback.push(FontFallbackRule {
        script: "hani".to_owned(),
        language: Some("JA-JP".to_owned()),
        families: vec!["Unregistered".to_owned(), " Noto Sans CJK SC ".to_owned()],
    });
    let engine = Engine::new(options).expect("engine");
    let text = "Bold 骨漢字";
    let han = text.find('骨').expect("Han text");
    for (language, face) in [
        ("ja", 1),
        ("ja-jp-u-nu-latn", 0),
        ("jag", 0),
        ("zh-Hans-CN", 0),
    ] {
        let style = ParagraphStyle {
            language: Some(language.to_owned()),
            ..ParagraphStyle::default()
        };
        let paragraph = layout(&engine, text, &style);
        assert_eq!(font_at(&paragraph, han), face, "{language}");
        assert_eq!(font_at(&paragraph, 0), 3, "script-only Latin fallback");
        assert!(paragraph.missing_characters().is_empty());
    }
    let explicit = ParagraphStyle {
        language: Some("ja".to_owned()),
        font_family: vec!["Noto Sans".to_owned(), "Noto Sans CJK SC".to_owned()],
        ..ParagraphStyle::default()
    };
    let paragraph = layout(&engine, text, &explicit);
    assert_eq!(font_at(&paragraph, 0), 2);
    assert_eq!(font_at(&paragraph, han), 0);
}

#[test]
fn script_fallback_tries_less_specific_rules_and_families_that_cover_the_text() {
    let mut options = script_fallback_options();
    options.fonts.push(fixture("fonts/NotoSansSC-Subset.otf"));
    options.font_fallback.extend([
        FontFallbackRule {
            script: "Hani".to_owned(),
            language: Some("ja-JP".to_owned()),
            families: vec!["Unregistered".to_owned(), "Open Sans".to_owned()],
        },
        FontFallbackRule {
            script: "Hani".to_owned(),
            language: None,
            families: vec!["Noto Sans SC".to_owned()],
        },
    ]);
    let engine = Engine::new(options).expect("engine");
    let style = ParagraphStyle {
        language: Some("ja-JP".to_owned()),
        ..ParagraphStyle::default()
    };
    let paragraph = layout(&engine, "骨汉", &style);
    assert_eq!(font_at(&paragraph, 0), 1);
    assert_eq!(font_at(&paragraph, '骨'.len_utf8()), 4);
    assert!(paragraph.missing_characters().is_empty());
}

#[test]
fn script_fallback_takes_all_files_of_a_split_family() {
    let engine = Engine::new(EngineOptions {
        fonts: vec![
            fixture("fonts/NotoSansCJKsc-Subset.otf"),
            noto_sans_for('\u{100}', '\u{24f}'),
            noto_sans_for(' ', '\u{ff}'),
        ],
        font_fallback: vec![FontFallbackRule {
            script: "Latn".to_owned(),
            language: None,
            families: vec!["Noto Sans".to_owned()],
        }],
        ..EngineOptions::default()
    })
    .expect("engine");
    let paragraph = layout(&engine, "aă", &ParagraphStyle::default());
    assert_eq!(font_at(&paragraph, 0), 2);
    assert_eq!(font_at(&paragraph, 1), 1);
}

#[test]
fn script_fallback_becomes_eligible_after_registration() {
    let mut options = script_fallback_options();
    let japanese = options.fonts.remove(1);
    let engine = Engine::new(options).expect("engine");
    let style = ParagraphStyle {
        language: Some("ja-JP".to_owned()),
        ..ParagraphStyle::default()
    };
    assert_eq!(font_at(&layout(&engine, "骨", &style), 0), 0);
    engine
        .register_font(japanese)
        .expect("register Japanese face");
    assert_eq!(font_at(&layout(&engine, "骨", &style), 0), 3);
}

#[test]
fn invalid_font_fallback_rules_name_the_option_path() {
    let rule = || script_fallback_options().font_fallback.remove(0);
    for (bad_rule, path) in [
        (
            FontFallbackRule {
                script: "xxxx".to_owned(),
                ..rule()
            },
            "fontFallback[0].script",
        ),
        (
            FontFallbackRule {
                language: Some("ja_JP".to_owned()),
                ..rule()
            },
            "fontFallback[0].language",
        ),
        (
            FontFallbackRule {
                families: vec![" ".to_owned()],
                ..rule()
            },
            "fontFallback[0].families[0]",
        ),
    ] {
        let result = Engine::new(rentnerpdf::EngineOptions {
            font_fallback: vec![bad_rule],
            ..rentnerpdf::EngineOptions::default()
        });
        let error = result.err().expect("invalid rule");
        assert_error(&error, ErrorCode::InvalidDocument, path);
    }
}

/// The variable font alone.
fn variable_engine() -> Engine {
    engine_with(vec![fixture(VARIABLE)], Vec::new())
}

fn variations(paragraph: &Paragraph) -> Vec<(String, f32)> {
    paragraph.runs()[0]
        .variations()
        .map(|(tag, value)| (tag.to_owned(), value))
        .collect()
}

fn width(paragraph: &Paragraph) -> f32 {
    paragraph.width()
}

#[test]
fn one_variable_font_serves_every_weight_and_width() {
    let engine = variable_engine();
    let style = |weight: u16, stretch: f32| ParagraphStyle {
        font_weight: weight,
        font_stretch: stretch,
        ..ParagraphStyle::default()
    };
    let text = "Bold Condensed";
    let regular = layout(&engine, text, &style(400, 100.0));
    assert!(variations(&regular).is_empty(), "the default instance");
    let bold = layout(&engine, text, &style(700, 100.0));
    assert_eq!(variations(&bold), [("wght".to_owned(), 700.0)]);
    assert!(width(&bold) > width(&regular), "bold is wider");
    let condensed = layout(&engine, text, &style(400, 75.0));
    assert_eq!(variations(&condensed), [("wdth".to_owned(), 75.0)]);
    assert!(width(&condensed) < width(&regular), "condensed is narrower");
    // Values beyond the axes are clamped: Open Sans has wght 300–800 and
    // wdth 75–100.
    let clamped = layout(&engine, text, &style(950, 50.0));
    assert_eq!(
        variations(&clamped),
        [("wdth".to_owned(), 75.0), ("wght".to_owned(), 800.0)]
    );
    // One face for all of them.
    for paragraph in [&regular, &bold, &condensed, &clamped] {
        assert_eq!(paragraph.runs()[0].font().index(), 0);
    }
}

#[test]
fn font_variation_settings_override_the_css_axes() {
    let engine = variable_engine();
    let style = ParagraphStyle {
        font_weight: 700,
        font_variations: vec![
            FontVariation::new("wght", 650.0).expect("tag"),
            FontVariation::new("GRAD", 50.0).expect("tag"),
        ],
        ..ParagraphStyle::default()
    };
    let paragraph = layout(&engine, "Settings", &style);
    // `GRAD` is not an axis of the font and is ignored.
    assert_eq!(variations(&paragraph), [("wght".to_owned(), 650.0)]);
    assert!(FontVariation::new("toolong", 1.0).is_none());
}

#[test]
fn a_variable_font_has_no_italic_without_an_italic_axis() {
    let engine = variable_engine();
    let italic = ParagraphStyle {
        font_style: FontStyle::Italic,
        ..ParagraphStyle::default()
    };
    // No synthetic slant: the upright instance draws it.
    let paragraph = layout(&engine, "Regular", &italic);
    assert!(variations(&paragraph).is_empty());
}

#[test]
fn invalid_stretch_and_variation_values_are_rejected() {
    let engine = variable_engine();
    for style in [
        ParagraphStyle {
            font_stretch: 20.0,
            ..ParagraphStyle::default()
        },
        ParagraphStyle {
            font_variations: vec![FontVariation::new("wght", f32::NAN).expect("tag")],
            ..ParagraphStyle::default()
        },
    ] {
        let error = engine
            .layout_paragraph("Bold", &style)
            .expect_err("invalid");
        assert_eq!(error.code(), rentnerpdf::ErrorCode::InvalidDocument);
    }
}
