use super::*;

#[test]
fn canonicalizes_script_aliases_and_locale_tags() {
    assert_eq!(script_alias("haNI"), Some("Hani"));
    assert_eq!(script_alias("Qaac"), Some("Copt"));
    assert_eq!(script_alias("qaAI"), Some("Zinh"));
    assert_eq!(script_alias("hans"), Some("Hans"));
    assert_eq!(script_alias("Han"), None);
    assert_eq!(script_alias("abcd"), None);
}

#[test]
fn keeps_bidi_defaults_for_unassigned_characters() {
    assert_eq!(bidi_class('\u{0590}'), Class::R);
    assert_eq!(bidi_class('\u{20CF}'), Class::ET);
    assert_eq!(bidi_class('\u{0378}'), Class::L);
}

#[test]
fn fast_properties_preserve_their_boundaries() {
    assert_eq!(script('a'), *b"Latn");
    assert_eq!(script('7'), *b"Zyyy");
    assert_eq!(script('é'), *b"Latn");
    assert!(category('\u{00aa}') == Category::OtherLetter);
    assert!(category('a') == Category::Other);
    assert!(!is_upright_vertical('a'));
    assert!(is_upright_vertical('界'));
    assert!(!has_emoji_presentation('\u{2319}'));
    assert!(has_emoji_presentation('\u{231a}'));
    assert!(!is_emoji_modifier('\u{1f3fa}'));
    assert!(is_emoji_modifier('\u{1f3fb}'));
    assert!(is_emoji_modifier('\u{1f3ff}'));
    assert!(!is_emoji_modifier('\u{1f400}'));
    assert!(!is_regional_indicator('\u{1f1e5}'));
    assert!(is_regional_indicator('\u{1f1e6}'));
    assert!(is_regional_indicator('\u{1f1ff}'));
    assert!(!is_regional_indicator('\u{1f200}'));
}
