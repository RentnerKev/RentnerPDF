use rentnerpdf::text::{
    Hyphens, Paragraph, ParagraphStyle, TextAlign, TextDirection, TextWrapStyle,
};

use crate::common::{corpus, corpus_engine, engine, line_text};

const TEXT: &str = "Sehr geehrte Damen und Herren, anbei erhalten Sie die Rechnung für unsere \
    Lieferungen im November. Bitte überweisen Sie den Betrag innerhalb von 14 Tagen auf das \
    unten genannte Konto.";

fn layout(text: &str, style: &ParagraphStyle) -> Paragraph {
    engine().layout_paragraph(text, style).expect("layout")
}

fn justified(max_width: f32) -> ParagraphStyle {
    ParagraphStyle {
        text_align: TextAlign::Justify,
        max_width,
        ..ParagraphStyle::default()
    }
}

fn spaces(paragraph: &Paragraph, line: &rentnerpdf::text::Line) -> usize {
    line_text(paragraph, line).matches(' ').count()
}

#[test]
fn every_line_but_the_last_fills_the_width() {
    let paragraph = layout(TEXT, &justified(200.0));
    let ragged = layout(
        TEXT,
        &ParagraphStyle {
            max_width: 200.0,
            ..ParagraphStyle::default()
        },
    );
    let lines = paragraph.lines();
    assert!(lines.len() > 3);
    // Justification does not move breaks.
    assert_eq!(
        lines.iter().map(|line| line.clusters()).collect::<Vec<_>>(),
        ragged
            .lines()
            .iter()
            .map(|line| line.clusters())
            .collect::<Vec<_>>()
    );
    let (last, others) = lines.split_last().expect("lines");
    for (line, natural) in others.iter().zip(ragged.lines()) {
        assert!(
            (line.width() - 200.0).abs() < 1e-3,
            "width {}",
            line.width()
        );
        assert_eq!(line.x(), 0.0);
        let expected = (200.0 - natural.width()) / spaces(&paragraph, line) as f32;
        assert!((line.word_spacing() - expected).abs() < 1e-4);
        let fragments: f32 = line
            .fragments()
            .iter()
            .map(|fragment| fragment.width())
            .sum();
        assert!((fragments - 200.0).abs() < 1e-3);
    }
    // The last line is start-aligned at its natural width.
    assert_eq!(last.word_spacing(), 0.0);
    assert_eq!(last.x(), 0.0);
    assert_eq!(last.width(), ragged.lines().last().expect("lines").width());
}

#[test]
fn lines_before_a_forced_break_are_not_stretched() {
    let paragraph = layout("Erste Zeile\nzweite Zeile mit mehr Text", &justified(300.0));
    assert_eq!(paragraph.lines().len(), 2);
    assert!(
        paragraph
            .lines()
            .iter()
            .all(|line| line.word_spacing() == 0.0)
    );
}

#[test]
fn a_line_without_word_separators_stays_start_aligned() {
    let paragraph = layout("Donaudampfschifffahrt Kapitänsmütze", &justified(150.0));
    let first = &paragraph.lines()[0];
    assert_eq!(line_text(&paragraph, first), "Donaudampfschifffahrt");
    assert_eq!(first.word_spacing(), 0.0);
    assert_eq!(first.x(), 0.0);
    assert!(first.width() < 150.0);
}

#[test]
fn without_a_width_nothing_is_justified() {
    let paragraph = layout(TEXT, &justified(f32::INFINITY));
    assert_eq!(paragraph.lines().len(), 1);
    assert_eq!(paragraph.lines()[0].word_spacing(), 0.0);
}

#[test]
fn no_break_spaces_stretch_and_letter_spacing_is_kept() {
    let style = ParagraphStyle {
        letter_spacing: 1.0,
        ..justified(160.0)
    };
    let text = "Betrag 1\u{A0}234,56\u{A0}€ fällig am 01.12.2026 ohne Abzug";
    let paragraph = layout(text, &style);
    let first = &paragraph.lines()[0];
    assert!((first.width() - 160.0).abs() < 1e-3);
    let natural = layout(
        text,
        &ParagraphStyle {
            letter_spacing: 1.0,
            max_width: 160.0,
            ..ParagraphStyle::default()
        },
    );
    let separators = line_text(&paragraph, first)
        .chars()
        .filter(|&c| c == ' ' || c == '\u{A0}')
        .count();
    let expected = (160.0 - natural.lines()[0].width()) / separators as f32;
    assert!((first.word_spacing() - expected).abs() < 1e-4);
}

#[test]
fn justified_hyphenated_lines_fill_the_width_with_their_hyphen() {
    let style = ParagraphStyle {
        hyphens: Hyphens::Auto,
        language: Some("de".to_owned()),
        ..justified(110.0)
    };
    let text = "Die Zahlungserinnerung betrifft Rechnungsbeträge aus Lieferungen und Leistungen.";
    let paragraph = layout(text, &style);
    let lines = paragraph.lines();
    assert!(lines.iter().any(|line| line.is_hyphenated()));
    for line in &lines[..lines.len() - 1] {
        if spaces(&paragraph, line) > 0 {
            assert!(
                (line.width() - 110.0).abs() < 1e-3,
                "{:?}",
                line_text(&paragraph, line)
            );
        }
    }
}

#[test]
fn han_gaps_fill_wrapped_lines_without_word_spacing() {
    let engine = crate::common::documents_engine();
    let text = "中文没有\n中文没有空格每个字之间都\n中文没有";
    let max_width = 53.0;
    for text_wrap_style in [
        TextWrapStyle::Auto,
        TextWrapStyle::Balance,
        TextWrapStyle::Pretty,
    ] {
        let paragraph = engine
            .layout_paragraph(
                text,
                &ParagraphStyle {
                    text_wrap_style,
                    language: Some("zh-Hans".to_owned()),
                    ..justified(max_width)
                },
            )
            .expect("layout");
        let (last, wrapped) = paragraph.lines().split_last().expect("lines");
        let mut expanded = 0;
        for line in wrapped {
            assert_eq!(line.word_spacing(), 0.0);
            let line_text = &paragraph.text()[line.text()];
            let width = if line_text.ends_with('\n') {
                line_text.trim_end().chars().count() as f32 * 12.0
            } else {
                expanded += 1;
                max_width
            };
            assert!(
                (line.width() - width).abs() < 1e-3,
                "{text_wrap_style:?}: {line_text}"
            );
        }
        assert!(
            expanded > 0,
            "{text_wrap_style:?}: no wrapped line was justified"
        );
        assert!((last.width() - 48.0).abs() < 1e-3);
        assert_eq!(last.word_spacing(), 0.0);
    }
}

#[test]
fn visible_spaces_take_priority_over_han_gaps() {
    let engine = crate::common::documents_engine();
    let style = justified(55.0);
    let justified = engine
        .layout_paragraph("中文 没有空格每个", &style)
        .expect("layout");
    let natural = engine
        .layout_paragraph(
            "中文 没有空格每个",
            &ParagraphStyle {
                text_align: TextAlign::Start,
                ..style
            },
        )
        .expect("layout");
    let line = &justified.lines()[0];
    assert_eq!(line_text(&justified, line), "中文 没有");
    assert!((line.word_spacing() - (55.0 - natural.lines()[0].width())).abs() < 1e-3);
}

#[test]
fn thai_phrase_spaces_take_priority_when_present() {
    let engine = crate::common::documents_engine();
    let mut style = ParagraphStyle {
        language: Some("th".to_owned()),
        ..ParagraphStyle::default()
    };
    let first = "ภาษาไทย ไม่";
    let width = engine
        .layout_paragraph(first, &style)
        .expect("layout")
        .width();
    style.max_width = width + 5.0;
    style.text_align = TextAlign::Start;
    let natural = engine
        .layout_paragraph("ภาษาไทย ไม่ มีการ", &style)
        .expect("layout");
    style.text_align = TextAlign::Justify;
    let justified = engine
        .layout_paragraph("ภาษาไทย ไม่ มีการ", &style)
        .expect("layout");
    let line = &justified.lines()[0];
    let last = justified.lines().last().expect("last line");
    assert_eq!(line_text(&justified, line), first);
    assert!((line.width() - style.max_width).abs() < 1e-3);
    assert!((line.word_spacing() - (style.max_width - natural.lines()[0].width())).abs() < 1e-3);
    assert_eq!(last.word_spacing(), 0.0);
}

#[test]
fn right_to_left_and_mixed_font_lines_justify_alike() {
    let corpus = corpus();
    let engine = corpus_engine(&corpus);
    // Hebrew from the fallback font inside a Latin paragraph, and a Hebrew
    // paragraph: equal extra space per separator, whatever its font.
    for (text, direction) in [
        (
            "Die Lieferung שלום עולם erfolgt morgen früh an die genannte Adresse im Lager",
            TextDirection::Auto,
        ),
        (
            "שלום עולם זהו משפט ארוך בעברית שנשבר לכמה שורות כדי לבדוק יישור",
            TextDirection::Rtl,
        ),
    ] {
        let style = ParagraphStyle {
            direction,
            ..justified(150.0)
        };
        let paragraph = engine.layout_paragraph(text, &style).expect("layout");
        let lines = paragraph.lines();
        assert!(lines.len() > 1, "{text}");
        for line in &lines[..lines.len() - 1] {
            assert!(
                (line.width() - 150.0).abs() < 1e-3,
                "{:?}",
                line_text(&paragraph, line)
            );
            assert!(line.x().abs() < 1e-3);
            let mut x = 0.0;
            for fragment in line.fragments() {
                assert!((fragment.x() - x).abs() < 1e-3);
                x += fragment.width();
            }
        }
        // The last line keeps its start edge: right in RTL paragraphs.
        let last = lines.last().expect("lines");
        if last.is_rtl() {
            assert!((last.x() + last.width() - 150.0).abs() < 1e-3);
        } else {
            assert_eq!(last.x(), 0.0);
        }
    }
}
