use super::{grapheme_boundaries, line_boundaries};

#[test]
fn graphemes_use_byte_offsets_for_crlf_emoji_and_combining_marks() {
    let text = "\r\n👩🏽‍🚀e\u{301}🇩🇪";
    assert_eq!(
        grapheme_boundaries(text).collect::<Vec<_>>(),
        [0, 2, 17, 20, 28],
    );
    assert_eq!(grapheme_boundaries("").collect::<Vec<_>>(), [0]);
}

#[test]
fn line_breaks_respect_glue_zero_width_space_and_crlf() {
    let text = "A\u{a0}B C\u{200b}D\r\nE";
    assert_eq!(line_boundaries(text).collect::<Vec<_>>(), [0, 5, 9, 12, 13]);
    assert_eq!(line_boundaries("").collect::<Vec<_>>(), [0]);
}

#[test]
fn line_breaks_preserve_dictionary_and_feature_off_offsets() {
    // UTF-8 byte offsets from ICU4X 2.4.0's default dictionary segmenter.
    let samples: [(&str, &[usize]); 4] = [
        (
            "ภาษาไทยเป็นภาษาที่ไม่มีเว้นวรรค",
            &[0, 12, 21, 33, 45, 54, 69, 81, 93],
        ),
        (
            "ພາສາລາວເປັນພາສາທາງການຂອງລາວ",
            &[0, 12, 21, 33, 45, 63, 72, 81],
        ),
        (
            "ភាសាខ្មែរជាភាសាផ្លូវការនៃប្រទេសកម្ពុជា",
            &[0, 27, 33, 69, 75, 93, 114],
        ),
        ("မြန်မာစာမြန်မာစကားမြန်မာနိုင်ငံ", &[0, 18, 24, 42, 54, 93]),
    ];
    let mut mixed = String::new();
    let mut mixed_expected = vec![0];

    for (text, dictionary) in samples {
        let fallback = [0, text.len()];
        let expected = if cfg!(feature = "line-break-dictionaries") {
            dictionary
        } else {
            &fallback
        };
        assert_eq!(
            line_boundaries(text).collect::<Vec<_>>(),
            expected,
            "{text}"
        );

        mixed_expected.extend(expected[1..].iter().map(|offset| mixed.len() + offset));
        mixed.push_str(text);
    }

    assert_eq!(line_boundaries(&mixed).collect::<Vec<_>>(), mixed_expected);
}
