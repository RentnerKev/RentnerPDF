use rentnerpdf::text::ParagraphStyle;
use rentnerpdf::{Engine, EngineOptions};

use crate::common::{engine, line_text};

fn lines(text: &str) -> (String, Vec<String>) {
    let paragraph = engine()
        .layout_paragraph(text, &ParagraphStyle::default())
        .expect("layout");
    let lines = paragraph
        .lines()
        .iter()
        .map(|line| line_text(&paragraph, line).to_owned())
        .collect();
    (paragraph.text().to_owned(), lines)
}

#[test]
fn spaces_and_tabs_collapse_and_trim() {
    let (text, lines) = lines("  Hello \t  world  ");
    assert_eq!(text, "Hello world");
    assert_eq!(lines, ["Hello world"]);
}

#[test]
fn every_forced_break_kind_becomes_a_line_feed() {
    let (text, lines) = lines("a \r\n b\rc\u{2028}d\u{2029}e\u{85}f");
    assert_eq!(text, "a\nb\nc\nd\ne\nf");
    assert_eq!(lines, ["a", "b", "c", "d", "e", "f"]);
}

#[test]
fn a_trailing_forced_break_opens_no_line() {
    assert_eq!(lines("a\n").1, ["a"]);
    assert_eq!(lines("a\n\n").1, ["a", ""]);
    assert_eq!(lines("\na").1, ["", "a"]);
    assert_eq!(lines("\n").1, [""]);
}

#[test]
fn other_white_space_is_kept() {
    let text = "1\u{a0}234\u{2009}€\u{3000}x";
    assert_eq!(lines(text).0, text);
}

#[test]
fn empty_text_has_no_lines_and_needs_no_font() {
    let without_fonts = Engine::new(EngineOptions::default()).expect("engine");
    for text in ["", "   ", "\t "] {
        let paragraph = without_fonts
            .layout_paragraph(text, &ParagraphStyle::default())
            .expect("layout");
        assert!(paragraph.lines().is_empty());
        assert_eq!(paragraph.height(), 0.0);
    }
}

#[test]
fn an_empty_line_keeps_the_strut_height() {
    let paragraph = engine()
        .layout_paragraph("a\n\nb", &ParagraphStyle::default())
        .expect("layout");
    let heights: Vec<f32> = paragraph.lines().iter().map(|line| line.height()).collect();
    assert_eq!(heights.len(), 3);
    assert!(
        heights.iter().all(|&height| (height - 18.0).abs() < 1e-4),
        "{heights:?}"
    );
    assert!(paragraph.lines()[1].fragments().is_empty());
}
