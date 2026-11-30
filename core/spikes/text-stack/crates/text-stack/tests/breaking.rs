//! Line breaking, hyphenation and fragmentation on the shared model.

use text_stack::breaking::{BreakKind, Hyphenator, HypherHyphenator, breakpoints};
use text_stack::corpus::SAMPLES;
use text_stack::fonts::FontLibrary;
use text_stack::fragment::{FragmentRules, Placement, paginate, place};
use text_stack::model::ParagraphShaper;
use text_stack::own_variant::OwnShaper;
use text_stack::{Breaker, LaidOut, lay_out};

fn lay_out_sample(name: &str, breaker: Breaker) -> LaidOut {
    let library = FontLibrary::load_default().unwrap_or_else(|error| panic!("{error}"));
    let mut shaper = OwnShaper::new(&library);
    let sample = SAMPLES
        .iter()
        .find(|sample| sample.name == name)
        .unwrap_or_else(|| panic!("unknown sample {name}"));
    let stack = sample.font_stack();
    lay_out(
        &mut shaper,
        sample.text,
        &sample.style(&stack),
        sample.width,
        breaker,
    )
}

fn line_text(laid_out: &LaidOut, index: usize) -> &str {
    let line = &laid_out.lines[index].line;
    let paragraph = &laid_out.paragraph;
    let start = paragraph.clusters[line.start].text.start;
    let end = paragraph.clusters[line.end - 1].text.end;
    &paragraph.text[start..end]
}

#[test]
fn hypher_finds_german_and_english_points() {
    let mut positions = Vec::new();
    let german = HypherHyphenator::for_language("de-DE").unwrap_or_else(|| panic!("de"));
    german.hyphenate("Schifffahrt", &mut positions);
    assert_eq!(positions, [6]);
    positions.clear();
    let english = HypherHyphenator::for_language("en").unwrap_or_else(|| panic!("en"));
    english.hyphenate("hyphenation", &mut positions);
    assert_eq!(positions, [2, 6]);
    assert!(HypherHyphenator::for_language("ar").is_none());
}

#[test]
fn german_lines_break_at_hyphenation_points() {
    let laid_out = lay_out_sample("german-hyphenation", Breaker::Greedy);
    let hyphenated: Vec<_> = (0..laid_out.lines.len())
        .filter(|&index| laid_out.lines[index].line.hyphenated)
        .collect();
    assert!(!hyphenated.is_empty(), "no hyphenated line");
    for index in hyphenated {
        let text = line_text(&laid_out, index);
        assert!(
            text.chars().last().is_some_and(char::is_alphabetic),
            "hyphenated line must end inside a word: {text:?}"
        );
        let last = laid_out.lines[index]
            .items
            .last()
            .and_then(|item| item.hyphen);
        assert!(last.is_some(), "hyphen glyph missing");
    }
    for layout in &laid_out.lines {
        assert!(
            layout.width <= 150.0 + 0.01,
            "line overflows: {}",
            layout.width
        );
    }
}

#[test]
fn hyphenation_points_inside_ligatures_are_reported() {
    let laid_out = lay_out_sample("latin-ligatures-kerning", Breaker::Greedy);
    assert!(laid_out.hyphenation.inside_cluster > 0);
    let library = FontLibrary::load_default().unwrap_or_else(|error| panic!("{error}"));
    let mut shaper = OwnShaper::new(&library);
    let stack = [text_stack::fonts::SERIF];
    let style = text_stack::model::ParagraphStyle {
        font_size: 12.0,
        fonts: &stack,
        emoji_font: None,
        language: "en",
        rtl: None,
    };
    // "of-fice": the only point sits inside the "ffi" ligature cluster.
    let paragraph = shaper.shape("office", &style);
    let hyphenator = HypherHyphenator::for_language("en").unwrap_or_else(|| panic!("en"));
    let (points, stats) = breakpoints(&paragraph, Some(&hyphenator));
    assert_eq!(stats.points, 1);
    assert_eq!(stats.inside_cluster, 1);
    assert!(points.iter().all(|point| point.kind != BreakKind::Hyphen));
}

#[test]
fn optimal_breaking_evens_out_line_lengths() {
    let raggedness = |laid_out: &LaidOut, width: f32| -> f32 {
        let lines = &laid_out.lines;
        lines[..lines.len() - 1]
            .iter()
            .map(|line| (width - line.width).powi(2))
            .sum()
    };
    for name in ["german-hyphenation", "english-hyphenation"] {
        let width = SAMPLES
            .iter()
            .find(|sample| sample.name == name)
            .map_or(0.0, |sample| sample.width);
        let greedy = lay_out_sample(name, Breaker::Greedy);
        let optimal = lay_out_sample(name, Breaker::Optimal);
        assert!(
            raggedness(&optimal, width) <= raggedness(&greedy, width) + 0.01,
            "{name}: optimal {} vs greedy {}",
            raggedness(&optimal, width),
            raggedness(&greedy, width)
        );
    }
}

#[test]
fn fragmentation_honors_orphans_and_widows() {
    let rules = FragmentRules::default();
    let heights = [10.0; 6];
    // One line fits: an orphan, so the paragraph moves on.
    assert_eq!(place(&heights, 0, 15.0, rules), Placement::Wrap);
    // Five lines fit, but one widow would remain: break after four.
    assert_eq!(
        place(&heights, 0, 55.0, rules),
        Placement::Partial { end: 4 }
    );
    assert_eq!(place(&heights, 4, 100.0, rules), Placement::Full { end: 6 });
    assert_eq!(paginate(&heights, 15.0, 30.0, rules), [0..0, 0..3, 3..6]);
}

#[test]
fn fragmentation_always_makes_progress() {
    // A line taller than the page still lands on a page of its own.
    let heights = [10.0, 50.0, 10.0];
    let fragments = paginate(&heights, 30.0, 30.0, FragmentRules::default());
    assert_eq!(fragments.last().map(|range| range.end), Some(3));
    assert!(fragments.iter().all(|range| range.start <= range.end));
}
