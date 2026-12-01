//! Property tests for every breaker: random paragraphs of German and English
//! words (compounds, soft hyphens, numbers, forced breaks) at random widths,
//! with every wrap style, alignment and hyphenation mode.
//!
//! CI runs 64 cases per property. Run more locally, preferably in release:
//!
//! ```text
//! PROPTEST_CASES=2000 cargo test --release -p rentnerpdf --test text properties
//! ```

use proptest::prelude::*;
use proptest::test_runner::Config;
use rentnerpdf::text::{Hyphens, Paragraph, ParagraphStyle, TextAlign, TextWrapStyle};

use crate::common::engine;

const WORDS: &[&str] = &[
    "Rechnung",
    "Zahlungserinnerung",
    "Donaudampfschifffahrtsgesellschaft",
    "der",
    "a",
    "invoice",
    "hyphenation",
    "Lie\u{AD}fe\u{AD}rung",
    "E-Mail-Adresse",
    "1.234,56",
    "office",
    "Übertrag",
    "Kundennummer",
    "\n",
];

fn config() -> Config {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|cases| cases.parse().ok())
        .unwrap_or(64);
    Config {
        cases,
        ..Config::default()
    }
}

fn style() -> impl Strategy<Value = ParagraphStyle> {
    (
        prop_oneof![1 => Just(0.0f32), 1 => Just(f32::INFINITY), 8 => 10.0f32..400.0],
        prop::sample::select(vec![
            TextWrapStyle::Auto,
            TextWrapStyle::Pretty,
            TextWrapStyle::Balance,
        ]),
        prop::sample::select(vec![
            TextAlign::Start,
            TextAlign::Justify,
            TextAlign::Center,
        ]),
        prop::sample::select(vec![Hyphens::None, Hyphens::Manual, Hyphens::Auto]),
        prop::sample::select(vec!["de", "en-GB"]),
    )
        .prop_map(
            |(max_width, text_wrap_style, text_align, hyphens, language)| ParagraphStyle {
                max_width,
                text_wrap_style,
                text_align,
                hyphens,
                language: Some(language.to_owned()),
                ..ParagraphStyle::default()
            },
        )
}

fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(WORDS), 0..40).prop_map(|words| words.join(" "))
}

/// The invariants of a laid-out paragraph at `style.max_width`.
fn check(paragraph: &Paragraph, style: &ParagraphStyle) -> Result<(), TestCaseError> {
    let clusters = paragraph.clusters();
    let lines = paragraph.lines();
    // Every character is on exactly one line, in order.
    let mut end = 0;
    for line in lines {
        prop_assert_eq!(line.clusters().start, end);
        prop_assert!(line.clusters().end > line.clusters().start);
        end = line.clusters().end;
    }
    prop_assert_eq!(end, clusters.len());
    let mut text = String::new();
    for line in lines {
        text.push_str(&paragraph.text()[line.text()]);
    }
    prop_assert_eq!(text.as_str(), paragraph.text());

    for (index, line) in lines.iter().enumerate() {
        let range = line.clusters();
        // Lines end at opportunities or forced breaks.
        if range.end < clusters.len() {
            let forced = clusters[range.end - 1].is_hard_break();
            prop_assert!(forced || clusters[range.end].break_before());
            prop_assert_eq!(
                line.is_hyphenated(),
                !forced && clusters[range.end].is_hyphenation_point()
            );
        } else {
            prop_assert!(!line.is_hyphenated());
        }
        // Only a line without an inner opportunity may overflow.
        let inner = range
            .clone()
            .skip(1)
            .any(|index| clusters[index].break_before());
        prop_assert!(
            line.width() <= style.max_width + 1e-3 || !inner,
            "line {} is {} wide",
            index,
            line.width()
        );
        // Justified lines fill the width unless they end the paragraph or
        // before a forced break, overflow or have no separator.
        let last = index + 1 == lines.len() || clusters[range.end - 1].is_hard_break();
        if style.text_align == TextAlign::Justify && style.max_width.is_finite() && !last {
            if line.word_spacing() > 0.0 {
                prop_assert!((line.width() - style.max_width).abs() < 1e-2);
            }
        } else {
            prop_assert_eq!(line.word_spacing(), 0.0);
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn every_breaker_keeps_text_fits_and_is_deterministic(text in text(), style in style()) {
        let engine = engine();
        let paragraph = engine.layout_paragraph(&text, &style).expect("layout");
        check(&paragraph, &style)?;
        prop_assert_eq!(&paragraph, &engine.layout_paragraph(&text, &style).expect("layout"));
    }

    #[test]
    fn balanced_and_pretty_breaking_never_add_overflow(text in text(), style in style()) {
        let engine = engine();
        let greedy = ParagraphStyle { text_wrap_style: TextWrapStyle::Auto, ..style.clone() };
        let greedy = engine.layout_paragraph(&text, &greedy).expect("layout");
        let paragraph = engine.layout_paragraph(&text, &style).expect("layout");
        let overflow = |paragraph: &Paragraph| {
            paragraph
                .lines()
                .iter()
                .map(|line| (line.width() - style.max_width).max(0.0))
                .fold(0.0, f32::max)
        };
        // Every breaker overflows by the widest unbreakable segment at most.
        prop_assert!(overflow(&paragraph) <= overflow(&greedy) + 1e-3);
        if style.text_wrap_style == TextWrapStyle::Balance {
            prop_assert_eq!(paragraph.lines().len(), greedy.lines().len());
        }
    }
}
