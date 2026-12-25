use super::*;

#[test]
#[allow(
    clippy::unwrap_used,
    reason = "English patterns and the options are valid"
)]
fn explicit_before_supplies_the_missing_after_limit() {
    let language = Language::from_code(*b"en").unwrap();
    let defaults = CharacterLimits::new(None, language);
    assert_eq!((defaults.word, defaults.before, defaults.after), (5, 2, 3));

    let rules = HyphenationRules::new(&Hyphenation {
        min_word: Some(0),
        min_before: Some(1),
        exceptions: vec!["ab\u{ad}cd".to_owned()],
        ..Hyphenation::default()
    })
    .unwrap();
    let limits = CharacterLimits::new(Some(&rules), language);
    assert_eq!((limits.word, limits.before, limits.after), (0, 1, 1));
    assert_eq!(rules.points("abcd", &limits), Some(vec![2]));
}

#[test]
#[allow(
    clippy::unwrap_used,
    reason = "the case and accent exceptions are valid"
)]
fn case_insensitive_positions_follow_graphemes_in_the_original_spelling() {
    let rules = HyphenationRules::new(&Hyphenation {
        exceptions: vec![
            "groß\u{ad}artig".to_owned(),
            "cafe\u{301}\u{ad}ine".to_owned(),
        ],
        ..Hyphenation::default()
    })
    .unwrap();
    let limits = CharacterLimits {
        word: 6,
        before: 4,
        after: 3,
    };
    for (word, first) in [("GROẞARTIG", "GROẞ"), ("CAFE\u{301}INE", "CAFE\u{301}")] {
        assert_eq!(rules.points(word, &limits), Some(vec![first.len()]));
    }
    let limits = CharacterLimits {
        before: 5,
        ..limits
    };
    assert_eq!(rules.points("CAFE\u{301}INE", &limits), Some(Vec::new()));
}
