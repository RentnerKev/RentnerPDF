use rentnerpdf::ir::OverflowWrap;
use rentnerpdf::text::{Hyphens, Paragraph, ParagraphStyle, TextWrapStyle};

use crate::common::{engine, engine_with, extract, fixture, line_text};
use crate::fonts::{font_for, noto_sans_for};
use crate::support::layout;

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
        // One set of English patterns is embedded, the American one.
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
fn an_emergency_break_can_skip_a_hyphen_that_would_overflow() {
    for (text, width) in [("hyphenation", 8.0), ("office", 13.0)] {
        for overflow_wrap in [OverflowWrap::BreakWord, OverflowWrap::Anywhere] {
            let paragraph = layout(
                text,
                &ParagraphStyle {
                    overflow_wrap,
                    ..auto("en-US", width)
                },
            );
            assert!(paragraph.lines().len() > 1, "{overflow_wrap:?}");
            assert_eq!(
                paragraph
                    .lines()
                    .iter()
                    .map(|line| line_text(&paragraph, line))
                    .collect::<String>(),
                text,
            );
            for line in paragraph.lines() {
                assert!(
                    line.width() <= width + 0.001,
                    "{text}: {overflow_wrap:?}: {line:?}"
                );
                assert!(!line.is_hyphenated(), "{text}: {overflow_wrap:?}: {line:?}");
            }
        }
    }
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

/// The files of a split web font for Cyrillic have no hyphen.
#[test]
fn a_font_without_a_hyphen_takes_it_from_the_next_font() {
    let cyrillic = noto_sans_for('\u{400}', '\u{45f}');
    let latin = noto_sans_for(' ', '\u{ff}');
    let style = ParagraphStyle {
        max_width: 60.0,
        ..ParagraphStyle::default()
    };
    let text = "перенос\u{AD}слова";
    for fonts in [
        vec![cyrillic.clone(), latin.clone()],
        vec![latin, cyrillic.clone()],
    ] {
        let engine = engine_with(fonts, Vec::new());
        let paragraph = engine.layout_paragraph(text, &style).expect("layout");
        let lines = paragraph.lines();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].is_hyphenated());
        assert_eq!(line_text(&paragraph, &lines[0]), "перенос\u{AD}");
        assert!(paragraph.missing_characters().is_empty());

        let whole = |text: &str| {
            let style = ParagraphStyle::default();
            engine
                .layout_paragraph(text, &style)
                .expect("layout")
                .width()
        };
        let expected = whole("перенос") + whole("-");
        assert!((lines[0].width() - expected).abs() < 1e-3);
        // Without a break, nothing changes.
        assert!((whole(text) - whole("переносслова")).abs() < 1e-3);
    }

    // No font has a hyphen, or only one without a space for the soft hyphens
    // that stay invisible: the line still ends there.
    for fonts in [
        vec![cyrillic.clone()],
        vec![cyrillic, noto_sans_for('-', '-')],
    ] {
        let engine = engine_with(fonts, Vec::new());
        let paragraph = engine.layout_paragraph(text, &style).expect("layout");
        let lines = paragraph.lines();
        assert_eq!(lines.len(), 2);
        assert!(!lines[0].is_hyphenated());
        assert_eq!(line_text(&paragraph, &lines[0]), "перенос\u{AD}");
    }
}

#[test]
fn a_soft_hyphen_of_a_higher_font_leaves_the_line_as_it_is() {
    let cyrillic = noto_sans_for('\u{400}', '\u{45f}');
    let higher = font_for(&fixture("fonts/NotoSansCJKsc-Subset.otf"), ' ', '.');
    let engine = engine_with(vec![cyrillic, higher], Vec::new());
    let style = ParagraphStyle {
        max_width: 60.0,
        ..ParagraphStyle::default()
    };
    let height = |text: &str| {
        let paragraph = engine.layout_paragraph(text, &style).expect("layout");
        paragraph.lines()[0].height()
    };
    // The hyphen is visible in the first text and invisible in the second.
    let broken = engine
        .layout_paragraph("перенос\u{AD}слова", &style)
        .expect("layout");
    assert!(broken.lines()[0].is_hyphenated());
    assert!((height("перенос\u{AD}слова") - height("перенос")).abs() < 1e-4);
    assert!((height("пе\u{AD}ре") - height("пере")).abs() < 1e-4);
    assert!(height("пере-") > height("пере"));
}

#[test]
fn an_unbroken_soft_hyphen_stays_invisible() {
    let with = layout("Silben\u{AD}trennung", &ParagraphStyle::default());
    let without = layout("Silbentrennung", &ParagraphStyle::default());
    assert!(!with.lines()[0].is_hyphenated());
    assert!((with.width() - without.width()).abs() < 1e-4);
}

#[test]
fn hyphenation_reshapes_a_ligature_at_the_chosen_break() {
    let unbroken = layout("office", &auto("en", f32::INFINITY));
    let ffi = unbroken
        .clusters()
        .iter()
        .find(|cluster| &unbroken.text()[cluster.text()] == "ffi")
        .expect("Noto Sans ligates ffi when the word fits");
    assert_eq!(unbroken.cluster_glyphs(ffi).len(), 1);

    // The English patterns allow `of|fice`, inside `ffi`. Each side must
    // fit with the glyphs it uses at the break, including the drawn hyphen.
    let plain = ParagraphStyle::default();
    let first = layout("of", &plain);
    let first_with_hyphen = layout("of\u{2010}", &plain);
    let second = layout("fice", &plain);
    let max_width = first_with_hyphen.width().max(second.width());
    assert!(max_width < unbroken.width());

    for text_wrap_style in [
        TextWrapStyle::Auto,
        TextWrapStyle::Balance,
        TextWrapStyle::Pretty,
    ] {
        let wrapped = layout(
            "office",
            &ParagraphStyle {
                text_wrap_style,
                ..auto("en", max_width)
            },
        );
        assert_eq!(wrapped.lines().len(), 2, "{text_wrap_style:?}");
        assert!(wrapped.lines()[0].is_hyphenated());
        assert!(!wrapped.lines()[1].is_hyphenated());
        for (line, reference, width) in [
            (&wrapped.lines()[0], &first, first_with_hyphen.width()),
            (&wrapped.lines()[1], &second, second.width()),
        ] {
            assert_eq!(line_text(&wrapped, line), reference.text());
            assert!((line.width() - width).abs() < 1e-3);
            let glyphs = wrapped.clusters()[line.clusters()]
                .iter()
                .flat_map(|cluster| wrapped.cluster_glyphs(cluster));
            assert!(glyphs.eq(reference.glyphs()));
        }
    }

    // Both words offer a break inside a ligature. Only the longer word
    // needs it, and replacing that word must preserve the first line.
    let mixed = layout("office\ntraffic", &auto("en", unbroken.width() + 0.01));
    let lines: Vec<_> = mixed
        .lines()
        .iter()
        .map(|line| line_text(&mixed, line))
        .collect();
    assert_eq!(lines, ["office", "traf", "fic"]);
    assert_eq!(&mixed.text()[mixed.lines()[0].text()], "office\n");
    assert!(
        mixed
            .clusters()
            .iter()
            .any(|cluster| &mixed.text()[cluster.text()] == "ffi")
    );

    // A word in a larger shaping run can interact with its neighbors via
    // font lookups. Its original ligature is kept in this case.
    let neighboring = layout("X office", &auto("en", max_width));
    assert_eq!(
        neighboring
            .lines()
            .iter()
            .map(|line| line_text(&neighboring, line))
            .collect::<Vec<_>>(),
        ["X", "office"]
    );
    assert!(neighboring.lines().iter().all(|line| !line.is_hyphenated()));
}

#[test]
fn a_soft_hyphen_inside_a_ligature_keeps_its_text_range() {
    let text = "of\u{AD}fice";
    let narrow = ParagraphStyle {
        max_width: 25.0,
        ..ParagraphStyle::default()
    };
    let paragraph = layout(text, &narrow);
    let [first, second] = paragraph.lines() else {
        panic!("expected two lines for {text:?}");
    };
    assert_eq!(line_text(&paragraph, first), "of\u{AD}");
    assert_eq!(line_text(&paragraph, second), "fice");
    assert!(first.is_hyphenated());
    assert_eq!(
        &paragraph.text()[paragraph.clusters()[first.clusters().end - 1].text()],
        "\u{AD}"
    );
    assert!(paragraph.width() <= narrow.max_width);

    let unbroken = layout(text, &ParagraphStyle::default());
    assert!(
        unbroken
            .clusters()
            .iter()
            .any(|cluster| &text[cluster.text()] == "f\u{AD}fi")
    );
    let disabled = layout(
        text,
        &ParagraphStyle {
            hyphens: Hyphens::None,
            ..narrow.clone()
        },
    );
    assert_eq!(disabled.lines().len(), 1);
    assert_eq!(disabled.glyphs(), unbroken.glyphs());
    let competing_points = layout("of\u{AD}f\u{AD}ice", &narrow);
    assert_eq!(competing_points.lines().len(), 1);
    assert!(!competing_points.lines()[0].is_hyphenated());

    let long = layout(&("of\u{AD}fice".to_owned() + &"x".repeat(256)), &narrow);
    assert_eq!(long.lines().len(), 1);
    assert!(!long.lines()[0].is_hyphenated());
}

#[test]
fn hyphenation_is_deterministic() {
    let text = "Rechnungsbetrag Lieferbedingungen Zahlungserinnerung Kundennummer";
    let style = auto("de", 70.0);
    assert_eq!(layout(text, &style), layout(text, &style));
}

#[test]
fn inline_text_hyphenates_with_the_patterns_of_its_own_language() {
    // The paragraph's `hyphens-auto` turns hyphenation on; the `lang` of
    // each inline run picks the patterns for its words.
    let lines = |paragraph: &str, span: &str| {
        let document = serde_json::json!({
            "v": 1,
            "pages": [{ "children": [{
                "t": "text",
                "lang": paragraph,
                "className": "hyphens-auto w-[30pt]",
                "text": [{ "t": "span", "lang": span, "text": "hyphenation" }],
            }] }],
        });
        let pdf = engine()
            .render(document.to_string().as_bytes())
            .expect("render");
        extract::lines(&pdf)
    };
    let (english, german) = (lines("en", "en"), lines("de", "de"));
    assert_ne!(english, german);
    assert_eq!(lines("de", "en"), english);
    assert_eq!(lines("en", "de"), german);
    // Without patterns for the run's language, its words stay whole.
    let unhyphenated = lines("de", "ja");
    assert!(
        unhyphenated.iter().all(|line| !line.ends_with('\u{AD}')),
        "{unhyphenated:?}"
    );
}

/// `text` with its accented letters decomposed (NFD).
fn decomposed(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'ä' => "a\u{308}".to_owned(),
            'ö' => "o\u{308}".to_owned(),
            'ü' => "u\u{308}".to_owned(),
            'Ü' => "U\u{308}".to_owned(),
            'é' => "e\u{301}".to_owned(),
            'í' => "i\u{301}".to_owned(),
            'ñ' => "n\u{303}".to_owned(),
            _ => c.to_string(),
        })
        .collect()
}

#[test]
fn decomposed_accents_hyphenate_like_composed_letters() {
    // Text is not normalized: the patterns see a letter and its combining
    // mark as the composed letter.
    for (language, word) in [
        ("de", "Rechnungsbeträge"),
        ("de", "Überprüfung"),
        ("fr", "télécommunication"),
        ("es", "pequeñísimo"),
    ] {
        let composed = points(&layout(word, &auto(language, f32::INFINITY)));
        assert!(composed.contains('-'), "{word}");
        let paragraph = layout(&decomposed(word), &auto(language, f32::INFINITY));
        assert_eq!(points(&paragraph), decomposed(&composed), "{language}");
    }
}

#[test]
fn decomposed_accents_hyphenate_like_composed_letters_beside_exceptions() {
    // Words without an exception fall back to the patterns.
    let lines = |text: &str| {
        let document = serde_json::json!({
            "v": 1,
            "hyphenation": { "exceptions": ["nothing"] },
            "pages": [{ "children": [{
                "t": "text",
                "lang": "de",
                "className": "hyphens-auto w-[40pt]",
                "text": text,
            }] }],
        });
        let pdf = engine()
            .render(document.to_string().as_bytes())
            .expect("render");
        extract::lines(&pdf)
            .iter()
            .map(|line| decomposed(line))
            .collect::<Vec<_>>()
    };
    let word = "Rechnungsbeträge";
    assert_eq!(lines(&decomposed(word)), lines(word));
}
