use super::{grapheme_boundaries, line_boundaries};

#[test]
fn ascii_break_paths_match_control_and_printable_pairs() -> Result<(), std::str::Utf8Error> {
    for left in 0..=127 {
        for right in 0..=127 {
            let bytes = [left, right];
            let text = std::str::from_utf8(&bytes)?;
            let expected: &[usize] = if bytes == *b"\r\n" {
                &[0, 2]
            } else {
                &[0, 1, 2]
            };
            assert!(grapheme_boundaries(text).eq(expected.iter().copied()));
            assert!(line_boundaries(text).eq(super::line::unicode_line_boundaries(text)));
        }
    }
    for text in ["(1,234.56%) $7.00", "a\x00b\r\nc\t  d", "([foo]) #bar:word"] {
        assert!(line_boundaries(text).eq(super::line::unicode_line_boundaries(text)));
    }
    Ok(())
}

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

#[test]
fn lao_lo_ling_stays_inside_its_word() {
    // U+0EA3 LAO LETTER LO LING (offset 12) is a complex (SA) letter like
    // its neighbours; it must not split the Lao run into three. The vowel
    // sign after it (offset 15) belongs to its grapheme.
    let text = "ອາເມຣິກາ";
    let boundaries = line_boundaries(text).collect::<Vec<_>>();
    assert!(!boundaries.contains(&15), "{boundaries:?}");
    if !cfg!(feature = "line-break-dictionaries") {
        assert_eq!(boundaries, [0, text.len()]);
    }
}
