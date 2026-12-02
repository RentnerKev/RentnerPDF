//! Bidi internals: the helpers, the algorithm on any input, and the two
//! comparisons in their own modules (unicode-bidi, the Unicode
//! conformance files).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

mod conformance;
mod differential;

use std::time::{Duration, Instant};

use proptest::prelude::*;

use super::*;

#[test]
fn the_first_strong_character_decides() {
    assert_eq!(
        first_strong_direction("123 שלום abc"),
        Some(TextDirection::Rtl)
    );
    assert_eq!(
        first_strong_direction("(Hallo) مرحبا"),
        Some(TextDirection::Ltr)
    );
    assert_eq!(first_strong_direction("123 – 456"), None);
    // An isolate's content does not count.
    assert_eq!(
        first_strong_direction("\u{2067}abc\u{2069} שלום"),
        Some(TextDirection::Rtl)
    );
}

#[test]
fn reordering_reverses_runs_by_level() {
    assert_eq!(visual_order(&[0, 0, 0]), [0, 1, 2]);
    assert_eq!(visual_order(&[1, 1, 1]), [2, 1, 0]);
    // Digits (level 2) inside right-to-left text keep their own order.
    assert_eq!(visual_order(&[1, 2, 1]), [2, 1, 0]);
    assert_eq!(visual_order(&[1, 2, 2, 1]), [3, 1, 2, 0]);
    // A right-to-left phrase inside left-to-right text.
    assert_eq!(visual_order(&[0, 1, 1, 0]), [0, 2, 1, 3]);
}

#[test]
fn paragraphs_end_after_their_separator() {
    let chars: Vec<char> = "abc\nאבג\u{2029}\nx".chars().collect();
    let mut levels = Vec::new();
    let paragraphs = resolve_levels(&chars, TextDirection::Auto, &mut levels);
    assert_eq!(paragraphs, [(0..4, 0), (4..8, 1), (8..9, 0), (9..10, 0)]);
    assert_eq!(levels, [0, 0, 0, 0, 1, 1, 1, 1, 0, 0]);
    assert!(resolve_levels(&[], TextDirection::Rtl, &mut levels).is_empty());
    assert!(levels.is_empty());
}

/// Every check of `resolve_levels` on one text: no panic, one level per
/// character within the depth limit, paragraphs that tile the text.
fn check(chars: &[char], direction: TextDirection) {
    let mut levels = Vec::new();
    let paragraphs = resolve_levels(chars, direction, &mut levels);
    assert_eq!(levels.len(), chars.len());
    assert!(levels.iter().all(|&level| level <= 126));
    let mut end = 0;
    for (range, level) in &paragraphs {
        assert_eq!(range.start, end);
        assert!(range.end > range.start && *level <= 1);
        end = range.end;
    }
    assert_eq!(end, chars.len());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// Any characters, mostly from the ranges that carry bidi classes.
    #[test]
    fn any_text_resolves(
        chars in prop::collection::vec(
            prop_oneof![
                any::<char>(),
                (0u32..0x3100).prop_filter_map("scalar", char::from_u32),
                (0x2000u32..0x2070).prop_filter_map("scalar", char::from_u32),
            ],
            0..600,
        ),
        direction in prop::sample::select(vec![TextDirection::Auto, TextDirection::Ltr, TextDirection::Rtl]),
    ) {
        check(&chars, direction);
    }
}

/// Adversarial texts stay linear: deep nesting, unmatched controls and
/// bracket floods resolve without recursion and in bounded time.
#[test]
fn adversarial_texts_resolve_in_linear_time() {
    let repeat = |text: &str, count: usize| text.repeat(count).chars().collect::<Vec<char>>();
    let texts = [
        repeat("\u{2068}", 100_000),
        repeat("\u{2067}a(", 50_000),
        repeat("\u{202B}\u{202E}\u{2066}\u{2069}\u{202C}", 40_000),
        [repeat("(", 100_000), repeat("\u{5D0})", 100_000)].concat(),
        repeat("(a)\u{5D0}", 50_000),
        repeat("1,\u{660}+%\u{300}\u{200D}", 30_000),
    ];
    for chars in texts {
        let start = Instant::now();
        check(&chars, TextDirection::Auto);
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{} characters",
            chars.len()
        );
    }
}
