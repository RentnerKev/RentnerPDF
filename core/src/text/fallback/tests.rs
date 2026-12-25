use super::is_emoji_presentation;

fn emoji(text: &str) -> bool {
    is_emoji_presentation(&text.chars().collect::<Vec<_>>())
}

#[test]
fn emoji_presentation_follows_uts_51() {
    assert!(emoji("😀"));
    assert!(emoji("🇩🇪"));
    assert!(emoji("👍🏽"));
    assert!(emoji("👩‍💻"));
    assert!(emoji("1\u{FE0F}\u{20E3}"));
    assert!(emoji("❤\u{FE0F}"));
    // Text presentation by default or by U+FE0E.
    assert!(!emoji("❤"));
    assert!(!emoji("😀\u{FE0E}"));
    assert!(!emoji("1"));
    assert!(!emoji("A"));
    assert!(!emoji("©"));
}

#[test]
fn only_joiners_between_emoji_force_emoji_presentation() {
    // Joined emoji, also without U+FE0F after a text-default emoji.
    assert!(emoji("🏳\u{200D}🌈"));
    assert!(emoji("❤\u{200D}🔥"));
    assert!(emoji("🏳\u{FE0F}\u{200D}⚧\u{FE0F}"));
    // A joiner that joins no emoji, or nothing.
    assert!(!emoji("1\u{200D}"));
    assert!(!emoji("#\u{200D}"));
    assert!(!emoji("❤\u{200D}"));
    assert!(!emoji("क्\u{200D}ष"));
}
