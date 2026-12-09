use rentnerpdf::ir::OverflowWrap;
use rentnerpdf::text::{Hyphens, Paragraph, ParagraphStyle, TextAlign, TextWrapStyle};

use crate::common::{engine, line_text};
use crate::support::layout;

const TEXT: &str = "Sehr geehrte Damen und Herren, anbei erhalten Sie die Rechnung für unsere \
    Lieferungen im November. Bitte überweisen Sie den Betrag innerhalb von 14 Tagen auf das \
    unten genannte Konto. Bei Fragen stehen wir Ihnen jederzeit gerne zur Verfügung.";

fn wrap(text_wrap_style: TextWrapStyle, max_width: f32) -> ParagraphStyle {
    ParagraphStyle {
        text_wrap_style,
        max_width,
        ..ParagraphStyle::default()
    }
}

fn texts(paragraph: &Paragraph) -> Vec<&str> {
    paragraph
        .lines()
        .iter()
        .map(|line| line_text(paragraph, line))
        .collect()
}

/// Lines tile the text and none is wider than `max_width` unless it is one
/// unbreakable segment.
fn check_lines(paragraph: &Paragraph, max_width: f32) {
    let mut end = 0;
    for line in paragraph.lines() {
        assert_eq!(line.clusters().start, end);
        end = line.clusters().end;
        let inner_break = paragraph.clusters()[line.clusters()]
            .iter()
            .skip(1)
            .any(|cluster| cluster.break_before());
        assert!(
            line.width() <= max_width + 1e-3 || !inner_break,
            "{:?} is {} wide",
            line_text(paragraph, line),
            line.width()
        );
    }
    assert_eq!(end, paragraph.clusters().len());
}

#[test]
fn balancing_keeps_regular_breaks_when_every_word_fits() {
    let word = "MMMMMMMMMM";
    let max_width = layout(word, &ParagraphStyle::default()).width() + 0.1;
    for overflow_wrap in [OverflowWrap::BreakWord, OverflowWrap::Anywhere] {
        let paragraph = layout(
            "i MMMMMMMMMM i",
            &ParagraphStyle {
                overflow_wrap,
                ..wrap(TextWrapStyle::Balance, max_width)
            },
        );
        assert_eq!(texts(&paragraph), ["i", word, "i"], "{overflow_wrap:?}");
    }
}

#[test]
fn pretty_breaking_avoids_a_lonely_last_word() {
    let greedy = layout(TEXT, &wrap(TextWrapStyle::Auto, 372.0));
    let pretty = layout(TEXT, &wrap(TextWrapStyle::Pretty, 372.0));
    assert_eq!(texts(&greedy).last(), Some(&"Verfügung."));
    assert_eq!(
        texts(&pretty).last(),
        Some(&"Ihnen jederzeit gerne zur Verfügung.")
    );
    assert_eq!(pretty.lines().len(), greedy.lines().len());
    check_lines(&pretty, 372.0);
}

#[test]
fn pretty_ragged_lines_hyphenate_only_where_it_pays() {
    let hyphenated = |paragraph: &Paragraph| {
        paragraph
            .lines()
            .iter()
            .filter(|line| line.is_hyphenated())
            .count()
    };
    for width in [150.0, 170.0, 190.0, 210.0] {
        let style = |text_wrap_style| ParagraphStyle {
            hyphens: Hyphens::Auto,
            language: Some("de".to_owned()),
            ..wrap(text_wrap_style, width)
        };
        let greedy = layout(TEXT, &style(TextWrapStyle::Auto));
        let pretty = layout(TEXT, &style(TextWrapStyle::Pretty));
        check_lines(&pretty, width);
        assert!(hyphenated(&greedy) > 0, "{width}");
        // An uneven rag costs less than a hyphen in ragged text, and the
        // last line is never a lonely word here.
        assert_eq!(hyphenated(&pretty), 0, "{width}");
        assert_ne!(texts(&pretty).last(), Some(&"Verfügung."), "{width}");
    }
}

#[test]
fn pretty_lines_fit_and_keep_every_character_at_any_width() {
    for width in (40..420).step_by(9) {
        let width = width as f32;
        for align in [TextAlign::Start, TextAlign::Justify] {
            let style = ParagraphStyle {
                text_align: align,
                ..wrap(TextWrapStyle::Pretty, width)
            };
            check_lines(&layout(TEXT, &style), width);
        }
    }
}

#[test]
fn pretty_breaking_keeps_forced_breaks_and_overflowing_words() {
    let paragraph = layout(
        "Die Donaudampfschifffahrtsgesellschaft fährt\nab Passau",
        &wrap(TextWrapStyle::Pretty, 60.0),
    );
    assert_eq!(
        texts(&paragraph),
        [
            "Die",
            "Donaudampfschifffahrtsgesellschaft",
            "fährt",
            "ab Passau"
        ]
    );
}

#[test]
fn pretty_breaking_uses_hyphenation_points() {
    let style = ParagraphStyle {
        hyphens: Hyphens::Auto,
        language: Some("de".to_owned()),
        text_align: TextAlign::Justify,
        ..wrap(TextWrapStyle::Pretty, 120.0)
    };
    let text = "Die Zahlungserinnerung betrifft Rechnungsbeträge aus Lieferungen und \
        Leistungen des Abrechnungszeitraums.";
    let paragraph = layout(text, &style);
    check_lines(&paragraph, 120.0);
    let lines = paragraph.lines();
    assert!(lines.iter().any(|line| line.is_hyphenated()));
    for line in &lines[..lines.len() - 1] {
        assert!((line.width() - 120.0).abs() < 1e-3);
    }
    let joined: String = lines
        .iter()
        .map(|line| &paragraph.text()[line.text()])
        .collect();
    assert_eq!(joined, text);
}

#[test]
fn pretty_breaking_is_deterministic_and_handles_long_paragraphs() {
    let long = std::iter::repeat_n(TEXT, 40).collect::<Vec<_>>().join(" ");
    let style = ParagraphStyle {
        text_align: TextAlign::Justify,
        hyphens: Hyphens::Auto,
        language: Some("de".to_owned()),
        ..wrap(TextWrapStyle::Pretty, 260.0)
    };
    let paragraph = layout(&long, &style);
    assert!(paragraph.lines().len() > 200);
    check_lines(&paragraph, 260.0);
    assert_eq!(paragraph, layout(&long, &style));
}

#[test]
fn balanced_lines_keep_the_line_count_and_even_out_their_widths() {
    let heading = "Jahresabschluss und Lagebericht der Gesellschaft für das Geschäftsjahr 2026";
    for width in [150.0, 220.0, 300.0, 420.0] {
        let greedy = layout(heading, &wrap(TextWrapStyle::Auto, width));
        let balanced = layout(heading, &wrap(TextWrapStyle::Balance, width));
        check_lines(&balanced, width);
        assert_eq!(balanced.lines().len(), greedy.lines().len(), "{width}");
        let spread = |paragraph: &Paragraph| {
            let widths = paragraph.lines().iter().map(|line| line.width());
            let (min, max) = widths.fold((f32::MAX, 0.0_f32), |(min, max), width| {
                (min.min(width), max.max(width))
            });
            max - min
        };
        assert!(balanced.width() <= greedy.width() + 1e-3, "{width}");
        assert!(spread(&balanced) <= spread(&greedy) + 1e-3, "{width}");
    }
    let greedy = layout(heading, &wrap(TextWrapStyle::Auto, 420.0));
    let balanced = layout(heading, &wrap(TextWrapStyle::Balance, 420.0));
    assert_eq!(
        texts(&greedy),
        [
            "Jahresabschluss und Lagebericht der Gesellschaft für das Geschäftsjahr",
            "2026"
        ]
    );
    assert_eq!(
        texts(&balanced),
        [
            "Jahresabschluss und Lagebericht der",
            "Gesellschaft für das Geschäftsjahr 2026"
        ]
    );
}

/// Lays out on another thread and fails instead of hanging the suite.
fn layout_within(text: String, style: ParagraphStyle, seconds: u64) -> Paragraph {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(engine().layout_paragraph(&text, &style));
    });
    receiver
        .recv_timeout(std::time::Duration::from_secs(seconds))
        .expect("the paragraph is laid out in time")
        .expect("layout")
}

#[test]
fn balancing_very_wide_lines_terminates() {
    // Beyond 131,072 pt neighbouring floats are further apart than the
    // bisection's precision; it looped forever (Phase 7 review).
    let text = vec!["word"; 60].join(" ");
    let style = ParagraphStyle {
        font_size: 10_000.0,
        ..wrap(TextWrapStyle::Balance, 400_000.0)
    };
    let balanced = layout_within(text.clone(), style.clone(), 30);
    let greedy = layout(
        &text,
        &ParagraphStyle {
            text_wrap_style: TextWrapStyle::Auto,
            ..style
        },
    );
    assert_eq!(balanced.lines().len(), greedy.lines().len());
}

#[test]
fn total_fit_work_is_bounded_for_tiny_text() {
    // Tiny text on a wide line kept every breakpoint active, and justified
    // lines summed their separators again for every candidate: 20,000
    // words took minutes (Phase 7 review).
    let text = vec!["a"; 20_000].join(" ");
    let style = ParagraphStyle {
        font_size: 0.01,
        text_align: TextAlign::Justify,
        ..wrap(TextWrapStyle::Pretty, 14_000.0)
    };
    let paragraph = layout_within(text, style, 60);
    check_lines(&paragraph, 14_000.0);
}

#[test]
fn one_line_and_unlimited_paragraphs_are_not_balanced() {
    let short = layout("Kurzer Titel", &wrap(TextWrapStyle::Balance, 300.0));
    assert_eq!(short.lines().len(), 1);
    assert_eq!(texts(&short), ["Kurzer Titel"]);
    let unlimited = layout(TEXT, &wrap(TextWrapStyle::Balance, f32::INFINITY));
    assert_eq!(unlimited.lines().len(), 1);
}
