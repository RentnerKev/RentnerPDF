use super::{WhiteSpaceCollapse, collapse};

#[test]
fn modes_collapse_spaces_and_line_feeds_as_css() {
    let text = " \ta  b \r\n c\td \n";
    for (mode, expected) in [
        (WhiteSpaceCollapse::Collapse, "a b c d"),
        (WhiteSpaceCollapse::PreserveBreaks, "a b\nc d\n"),
        (WhiteSpaceCollapse::Preserve, "        a  b \n c      d \n"),
        (
            WhiteSpaceCollapse::BreakSpaces,
            "        a  b \n c      d \n",
        ),
    ] {
        assert_eq!(collapse(text, mode), expected, "{mode:?}");
    }
}

#[test]
fn unchanged_text_stays_borrowed_and_forced_breaks_survive_collapsing() {
    for (text, mode) in [
        ("a b\nc", WhiteSpaceCollapse::PreserveBreaks),
        ("  a  b \n", WhiteSpaceCollapse::Preserve),
        ("a b", WhiteSpaceCollapse::Collapse),
    ] {
        assert!(matches!(
            collapse(text, mode),
            std::borrow::Cow::Borrowed(_)
        ));
    }
    assert_eq!(
        collapse("a\u{2028}b\u{0C}c", WhiteSpaceCollapse::Collapse),
        "a\nb\nc"
    );
    assert_eq!(collapse("ab\tc", WhiteSpaceCollapse::Preserve), "ab      c");
}

#[test]
fn segment_breaks_between_east_asian_wide_characters_disappear() {
    for (text, expected) in [
        ("日本語の\nテキスト", "日本語のテキスト"),
        ("句点。 \n 次", "句点。次"),
        ("zero\u{200B}\nwidth", "zero\u{200B}width"),
        ("漢字\nLatin", "漢字 Latin"),
        ("한국어\n문장", "한국어 문장"),
        ("日本 語", "日本 語"),
        // Vertical forms, small form variants and halfwidth symbols.
        ("\u{FE10}\n\u{FE11}", "\u{FE10}\u{FE11}"),
        ("\u{FE50}\n\u{FE51}", "\u{FE50}\u{FE51}"),
        ("\u{FFE8}\n\u{FFEE}", "\u{FFE8}\u{FFEE}"),
        // Yijing hexagrams, Tai Xuan Jing symbols and counting rods.
        ("\u{4DC0}\n\u{4DC1}", "\u{4DC0}\u{4DC1}"),
        ("\u{1D300}\n\u{1D360}", "\u{1D300}\u{1D360}"),
        // Tangut, Khitan, Jurchen, Kana Extended-B and Nüshu.
        ("\u{17000}\n\u{18B00}", "\u{17000}\u{18B00}"),
        ("\u{18E00}\n\u{16FE0}", "\u{18E00}\u{16FE0}"),
        ("\u{1AFF0}\n\u{1B170}", "\u{1AFF0}\u{1B170}"),
        // Enclosed ideographic supplement.
        ("\u{1F200}\n\u{1F210}", "\u{1F200}\u{1F210}"),
    ] {
        assert_eq!(
            collapse(text, WhiteSpaceCollapse::Collapse),
            expected,
            "{text:?}"
        );
    }
    // Without collapsing, a line feed stays a forced break.
    assert_eq!(
        collapse("日本\n語", WhiteSpaceCollapse::PreserveBreaks),
        "日本\n語"
    );
}
