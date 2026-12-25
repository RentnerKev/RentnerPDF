use super::Need;

#[test]
fn scripts_need_shaping_as_far_as_their_glyphs_depend_on_each_other() {
    for (need, texts) in [
        (
            Need::None,
            &[
                "",
                "Zoë Łukasz",
                "Ελλάδα",
                "Москва",
                "漢字かな",
                "한글",
                "€ – …",
            ][..],
        ),
        (
            Need::Marks,
            &["e\u{301}", "ไทย", "\u{1112}\u{1161}\u{11ab}"],
        ),
        (
            Need::Shaping,
            &["سلام", "Order שלום", "हिन्दी", "မြန်မာ", "ខ្មែរ", "\u{1e900}"],
        ),
    ] {
        for text in texts {
            assert_eq!(Need::of(text), need, "{text}");
        }
    }
}
