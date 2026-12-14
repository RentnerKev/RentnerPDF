//! Complex scripts: itemization by script, Indic shaping, dictionary line
//! breaking for Thai and UAX #14 for Chinese.

use rentnerpdf::Engine;
use rentnerpdf::text::{Paragraph, ParagraphStyle};

use crate::common::{engine_with, fixture, noto_sans};

fn engine() -> Engine {
    engine_with(
        vec![
            noto_sans("NotoSans-Regular.ttf"),
            fixture("fonts/NotoSansDevanagari-Subset.ttf"),
            fixture("fonts/NotoSansThai-Regular.ttf"),
            fixture("fonts/NotoSansSC-Subset.otf"),
        ],
        Vec::new(),
    )
}

fn layout(text: &str, max_width: f32, language: &str) -> Paragraph {
    engine()
        .layout_paragraph(
            text,
            &ParagraphStyle {
                max_width,
                language: Some(language.to_owned()),
                ..ParagraphStyle::default()
            },
        )
        .expect("layout")
}

fn glyph_ids(paragraph: &Paragraph) -> Vec<u32> {
    paragraph.glyphs().iter().map(|glyph| glyph.id()).collect()
}

#[test]
fn combining_mark_after_non_joiner_preserves_text_ranges() {
    let source = "a\u{200c}\u{0301}";
    let paragraph = layout(source, f32::INFINITY, "en");
    let ranges: Vec<_> = paragraph
        .clusters()
        .iter()
        .map(|cluster| cluster.text())
        .collect();
    assert_eq!(ranges, [0..1, 1..source.len()]);
}

#[test]
fn runs_carry_their_script() {
    let paragraph = layout("Hindi हिन्दी, Thai ไทย, 中文", f32::INFINITY, "en");
    let scripts: Vec<&str> = paragraph.runs().iter().map(|run| run.script()).collect();
    for script in ["Latn", "Deva", "Thai", "Hani"] {
        assert!(scripts.contains(&script), "{script} in {scripts:?}");
    }
}

#[test]
fn devanagari_conjuncts_form_one_cluster() {
    let paragraph = layout("क्ष", f32::INFINITY, "hi");
    assert_eq!(paragraph.clusters().len(), 1, "one grapheme cluster");
    let ka = glyph_ids(&layout("क", f32::INFINITY, "hi"));
    let ssa = glyph_ids(&layout("ष", f32::INFINITY, "hi"));
    let conjunct = glyph_ids(&paragraph);
    // The conjunct is its own glyph, not ka + virama + ssa.
    assert_eq!(conjunct.len(), 1, "{conjunct:?}");
    assert_ne!(conjunct, ka);
    assert_ne!(conjunct, ssa);
}

#[test]
fn the_i_matra_is_drawn_before_its_consonant() {
    let paragraph = layout("कि", f32::INFINITY, "hi");
    assert_eq!(paragraph.clusters().len(), 1);
    let glyphs = glyph_ids(&paragraph);
    let ka = glyph_ids(&layout("क", f32::INFINITY, "hi"));
    assert_eq!(glyphs.len(), 2, "{glyphs:?}");
    // Paint order: the matra left of the consonant it follows logically.
    assert_eq!(glyphs[1], ka[0]);
}

#[test]
fn thai_breaks_between_dictionary_words() {
    let text = "ภาษาไทยไม่มีการเว้นวรรคระหว่างคำ";
    let paragraph = layout(text, f32::INFINITY, "th");
    let opportunities: Vec<&str> = paragraph
        .clusters()
        .iter()
        .filter(|cluster| cluster.break_before())
        .map(|cluster| &text[cluster.text().start..])
        .collect();
    // Words, not characters: ภาษา|ไทย|ไม่|มี|การ|เว้น|วรรค|ระหว่าง|คำ.
    assert!(opportunities.len() >= 5, "{opportunities:?}");
    assert!(opportunities.iter().any(|rest| rest.starts_with("ไทย")));
    assert!(opportunities.iter().any(|rest| rest.starts_with("ระหว่าง")));
    // Never inside a syllable: no opportunity before a combining vowel or tone mark.
    for rest in &opportunities {
        let first = rest.chars().next().expect("character");
        assert!(
            !('\u{0E31}'..='\u{0E3A}').contains(&first)
                && !('\u{0E47}'..='\u{0E4E}').contains(&first),
            "break before a mark: {rest}"
        );
    }
    // A narrow line wraps between those words.
    let narrow = layout(text, 60.0, "th");
    assert!(narrow.lines().len() > 1);
    for line in narrow.lines().iter().skip(1) {
        let start = line.text().start;
        assert!(
            opportunities
                .iter()
                .any(|rest| text.len() - rest.len() == start)
        );
    }
}

#[test]
fn chinese_breaks_between_ideographs_but_not_before_closing_punctuation() {
    let text = "中文没有空格，每个字之间都可以换行。";
    let paragraph = layout(text, 60.0, "zh-CN");
    assert!(paragraph.lines().len() > 2);
    for line in paragraph.lines() {
        let first = paragraph.text()[line.text()]
            .chars()
            .next()
            .expect("character");
        assert!(!['，', '。'].contains(&first), "a line starts with {first}");
    }
    let comma = text.find('，').expect("comma");
    let before_comma = paragraph
        .clusters()
        .iter()
        .find(|cluster| cluster.text().start == comma)
        .expect("comma cluster");
    assert!(!before_comma.break_before());
}
