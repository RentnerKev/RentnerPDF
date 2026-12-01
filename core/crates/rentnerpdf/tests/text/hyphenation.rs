use rentnerpdf::text::{Hyphens, Paragraph, ParagraphStyle};

use crate::common::{engine, line_text};

fn layout(text: &str, style: &ParagraphStyle) -> Paragraph {
    engine().layout_paragraph(text, style).expect("layout")
}

fn auto(language: &str, max_width: f32) -> ParagraphStyle {
    ParagraphStyle {
        hyphens: Hyphens::Auto,
        language: Some(language.to_owned()),
        max_width,
        ..ParagraphStyle::default()
    }
}

/// The word with a `-` at every hyphenation point.
fn points(paragraph: &Paragraph) -> String {
    let mut out = String::new();
    for cluster in paragraph.clusters() {
        if cluster.break_before() && cluster.is_hyphenation_point() {
            out.push('-');
        }
        out.push_str(&paragraph.text()[cluster.text()]);
    }
    out
}

#[test]
fn every_default_language_has_patterns() {
    for (language, word, expected) in [
        ("de-DE", "Silbentrennung", "Sil-ben-tren-nung"),
        ("de-CH", "Rechnungsbetrag", "Rech-nungs-be-trag"),
        ("en-US", "hyphenation", "hy-phen-ation"),
        // hypher ships one set of English patterns, the American one.
        ("en-GB", "hyphenation", "hy-phen-ation"),
        ("fr", "constitution", "consti-tu-tion"),
        ("es", "computadora", "compu-tado-ra"),
        ("it", "programmazione", "pro-gram-ma-zio-ne"),
    ] {
        let paragraph = layout(word, &auto(language, f32::INFINITY));
        assert_eq!(points(&paragraph), expected, "{language}");
    }
}

/// Dutch patterns are under LPPL; the `hyphenation-dutch` feature embeds them.
#[test]
fn dutch_patterns_come_with_their_feature() {
    let paragraph = layout("ziekenhuis", &auto("nl-NL", f32::INFINITY));
    let expected = if cfg!(feature = "hyphenation-dutch") {
        "zie-ken-huis"
    } else {
        "ziekenhuis"
    };
    assert_eq!(points(&paragraph), expected);
}

#[test]
fn language_tags_are_matched_by_their_primary_subtag() {
    assert_eq!(
        points(&layout("Silbentrennung", &auto("DE_at", f32::INFINITY))),
        "Sil-ben-tren-nung"
    );
    for language in ["zz", "ja-JP", "deu", ""] {
        let paragraph = layout("Silbentrennung", &auto(language, f32::INFINITY));
        assert_eq!(points(&paragraph), "Silbentrennung", "{language:?}");
    }
}

#[test]
fn auto_hyphenation_needs_a_language_and_hyphens_auto() {
    let without_language = ParagraphStyle {
        hyphens: Hyphens::Auto,
        ..ParagraphStyle::default()
    };
    assert_eq!(
        points(&layout("Silbentrennung", &without_language)),
        "Silbentrennung"
    );
    for hyphens in [Hyphens::Manual, Hyphens::None] {
        let style = ParagraphStyle {
            hyphens,
            ..auto("de", f32::INFINITY)
        };
        assert_eq!(points(&layout("Silbentrennung", &style)), "Silbentrennung");
    }
}

#[test]
fn short_words_and_word_edges_are_not_hyphenated() {
    let paragraph = layout("Haus Ofen Daten Abend", &auto("de", f32::INFINITY));
    // Four letters are too short; at least two letters stay on each side.
    assert_eq!(points(&paragraph), "Haus Ofen Da-ten Abend");
    let english = layout("enough several", &auto("en", f32::INFINITY));
    // English keeps three letters after the last point.
    assert_eq!(points(&english), "enough sev-eral");
}

#[test]
fn letters_between_punctuation_and_digits_are_words() {
    let paragraph = layout(
        "(Lieferungen) E-Mail-Adresse 2026Rechnungen",
        &auto("de", f32::INFINITY),
    );
    assert_eq!(
        points(&paragraph),
        "(Lie-fe-run-gen) E-Mail-Adres-se 2026Rech-nun-gen"
    );
}

#[test]
fn hyphenated_lines_end_with_a_hyphen_within_the_width() {
    let text = "Die Silbentrennungsregeln der Rechtschreibung gelten für Zusammensetzungen.";
    let style = auto("de", 90.0);
    let paragraph = layout(text, &style);
    let lines = paragraph.lines();
    assert!(lines.iter().any(|line| line.is_hyphenated()));
    let mut joined = String::new();
    for line in lines {
        assert!(
            line.width() <= 90.0 + 1e-3,
            "{:?}",
            line_text(&paragraph, line)
        );
        joined.push_str(&paragraph.text()[line.text()]);
        if line.is_hyphenated() {
            // The line ends inside a word, at a point.
            let next = &paragraph.clusters()[line.clusters().end];
            assert!(next.is_hyphenation_point());
            assert!(!line_text(&paragraph, line).ends_with(' '));
        }
    }
    // The hyphens are drawn, not inserted into the text.
    assert_eq!(joined, text);

    let unhyphenated = layout(
        text,
        &ParagraphStyle {
            max_width: 90.0,
            ..ParagraphStyle::default()
        },
    );
    assert!(lines.len() <= unhyphenated.lines().len());
}

#[test]
fn the_hyphen_counts_for_the_line_width() {
    let paragraph = layout("Silbentrennung", &auto("de", 40.0));
    let first = &paragraph.lines()[0];
    assert!(first.is_hyphenated());
    let letters: f32 = paragraph.clusters()[first.clusters()]
        .iter()
        .map(|cluster| cluster.advance())
        .sum();
    let hyphen = first.width() - letters;
    // Noto Sans' hyphen is 322 units per 1000 at 12 pt.
    assert!(
        (hyphen - 0.322 * 12.0).abs() < 0.01,
        "hyphen width {hyphen}"
    );
    // The fragment carries the hyphen too.
    let fragments: f32 = first
        .fragments()
        .iter()
        .map(|fragment| fragment.width())
        .sum();
    assert!((fragments - first.width()).abs() < 1e-4);
}

#[test]
fn the_min_content_width_is_the_widest_syllable_with_its_hyphen() {
    let hyphenated = layout("Silbentrennung", &auto("de", 0.0));
    let plain = layout(
        "Silbentrennung",
        &ParagraphStyle {
            max_width: 0.0,
            ..ParagraphStyle::default()
        },
    );
    assert_eq!(plain.lines().len(), 1);
    assert_eq!(hyphenated.lines().len(), 4);
    assert!(hyphenated.width() < plain.width());
}

#[test]
fn soft_hyphens_break_with_a_hyphen_unless_hyphens_none() {
    let text = "Silben\u{AD}trennung";
    for hyphens in [Hyphens::Manual, Hyphens::Auto] {
        let style = ParagraphStyle {
            hyphens,
            language: Some("de".to_owned()),
            max_width: 60.0,
            ..ParagraphStyle::default()
        };
        let paragraph = layout(text, &style);
        let texts: Vec<&str> = paragraph
            .lines()
            .iter()
            .map(|line| line_text(&paragraph, line))
            .collect();
        // A word with a soft hyphen breaks only there, even with `auto`.
        assert_eq!(texts, ["Silben\u{AD}", "trennung"], "{hyphens:?}");
        assert!(paragraph.lines()[0].is_hyphenated());
        assert!(paragraph.lines()[0].width() <= 60.0 + 1e-3);
    }
    let none = ParagraphStyle {
        hyphens: Hyphens::None,
        max_width: 60.0,
        ..ParagraphStyle::default()
    };
    let paragraph = layout(text, &none);
    assert_eq!(paragraph.lines().len(), 1);
    assert!(
        !paragraph
            .clusters()
            .iter()
            .any(|cluster| cluster.break_before())
    );
}

#[test]
fn an_unbroken_soft_hyphen_stays_invisible() {
    let with = layout("Silben\u{AD}trennung", &ParagraphStyle::default());
    let without = layout("Silbentrennung", &ParagraphStyle::default());
    assert!(!with.lines()[0].is_hyphenated());
    assert!((with.width() - without.width()).abs() < 1e-4);
}

#[test]
fn ligature_clusters_keep_their_inner_points_unused() {
    // `of|fice` falls inside Noto Sans' `ffi` ligature: no point there.
    let paragraph = layout("office", &auto("en", f32::INFINITY));
    let ffi = paragraph
        .clusters()
        .iter()
        .find(|cluster| &paragraph.text()[cluster.text()] == "ffi");
    assert!(ffi.is_some(), "Noto Sans ligates ffi");
    assert_eq!(points(&paragraph), "office");
}

#[test]
fn hyphenation_is_deterministic() {
    let text = "Rechnungsbetrag Lieferbedingungen Zahlungserinnerung Kundennummer";
    let style = auto("de", 70.0);
    assert_eq!(layout(text, &style), layout(text, &style));
}
