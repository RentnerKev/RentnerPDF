use super::*;

#[test]
fn word_break_preserves_japanese_line_rules_and_coalesces_letters() {
    let mut analysis = Analysis::default();
    analysis.analyze("あぁ", TextDirection::Auto);
    analysis.apply_word_break(WordBreak::BreakAll);
    assert_eq!(analysis.break_before, [false, false]);

    analysis.analyze("日々日", TextDirection::Auto);
    assert!(analysis.break_before[2]);
    analysis.apply_word_break(WordBreak::KeepAll);
    assert_eq!(analysis.break_before, [false, false, false]);
}

#[test]
fn ascii_analysis_matches_unicode_tables_for_all_ascii_bytes() {
    let all_ascii: String = (0_u8..128).map(char::from).collect();
    let mut fast = Analysis::default();
    for direction in [TextDirection::Auto, TextDirection::Ltr, TextDirection::Rtl] {
        for text in [
            "",
            "12, 3",
            "12\r\nWord\r\n",
            "a\u{1c}b\u{1d}\u{1e}",
            &all_ascii,
        ] {
            // Leave prior Unicode analysis in these same scratch buffers.
            fast.analyze("éالعربية", direction);
            fast.analyze(text, direction);
            let mut reference = Analysis {
                chars: text.chars().collect(),
                offsets: text
                    .char_indices()
                    .map(|(index, _)| index)
                    .chain([text.len()])
                    .collect(),
                ..Analysis::default()
            };
            reference.analyze_bidi(direction);
            reference.analyze_scripts();
            reference.analyze_graphemes(text);
            reference.analyze_line_breaks(text);
            assert_eq!(fast.chars, reference.chars);
            assert_eq!(fast.offsets, reference.offsets);
            assert_eq!(fast.levels, reference.levels);
            assert_eq!(fast.scripts, reference.scripts);
            assert_eq!(fast.grapheme_start, reference.grapheme_start);
            assert_eq!(fast.break_before, reference.break_before);
            assert_eq!(fast.paragraphs, reference.paragraphs);
        }
    }
}

#[test]
fn thai_gap_eligibility_protects_attached_vowels_marks_controls_and_punctuation() {
    let mut analysis = Analysis::default();
    for (left, right, allowed) in [
        ("กิน", "ข้าว", true),
        ("ภาษา", "ไทย", true),
        ("น้ำ", "กิน", true),
        ("เ", "ข้าว", false),
        ("ก", "า", false),
        ("ก", "้", false),
        ("ก", "เ", false),
        ("ก\u{200d}", "ข้าว", false),
        ("ก\u{200c}", "ข้าว", false),
        ("ก", "ฯ", false),
        ("ๆ", "ข้าว", false),
        ("!", "ข้าว", false),
        ("า", "ข้าว", false),
    ] {
        analysis.analyze(&format!("{left}{right}"), TextDirection::Auto);
        // Exercise the guard even when ICU proposes a fallback boundary.
        analysis.break_before.fill(true);
        assert_eq!(
            analysis.expansion_gap_before(left.chars().count(), 0),
            allowed && cfg!(feature = "line-break-dictionaries"),
            "{left}|{right}"
        );
    }
}

#[test]
fn han_and_kana_gaps_respect_graphemes_and_punctuation() {
    let mut analysis = Analysis::default();
    analysis.analyze("漢か\u{3099}字カ。漢", TextDirection::Auto);
    let offsets = &analysis.offsets;
    assert!(analysis.expansion_gap_before(1, offsets[0]));
    assert!(!analysis.expansion_gap_before(2, offsets[1]));
    assert!(analysis.expansion_gap_before(3, offsets[1]));
    assert!(!analysis.expansion_gap_before(3, offsets[2]));
    assert!(analysis.expansion_gap_before(4, offsets[3]));
    assert!(!analysis.expansion_gap_before(5, offsets[4]));
    assert!(!analysis.expansion_gap_before(6, offsets[5]));
}

#[test]
fn simple_ltr_analysis_matches_unicode_tables() {
    let mut all_simple = String::new();
    for code in 0_u32..=0x2100 {
        if let Some(c) = char::from_u32(code)
            && (is_simple_latin_letter(c) || is_simple_common_char(c))
        {
            all_simple.push(c);
        }
    }
    let samples = [
        all_simple.as_str(),
        "1.234,56 €",
        "Überweisung – Rückzahlung „Büromaterial“ …\nNächste Zeile\t100 €",
        "\u{00AA}\u{00BA}\u{00D7}\u{00F7}\u{00A0}€",
    ];
    for text in samples {
        for direction in [TextDirection::Auto, TextDirection::Ltr] {
            let mut fast = Analysis::default();
            fast.analyze(text, direction);

            let mut slow = Analysis::default();
            for (offset, c) in text.char_indices() {
                slow.chars.push(c);
                slow.offsets.push(offset);
            }
            slow.offsets.push(text.len());
            slow.analyze_bidi(direction);
            slow.analyze_scripts();
            slow.analyze_graphemes(text);
            slow.analyze_line_breaks(text);

            assert_eq!(
                fast.levels, slow.levels,
                "levels mismatch for {text:?} {direction:?}"
            );
            assert_eq!(
                fast.paragraphs, slow.paragraphs,
                "paragraphs mismatch for {text:?}"
            );
            assert_eq!(fast.scripts, slow.scripts, "scripts mismatch for {text:?}");
            assert_eq!(
                fast.grapheme_start, slow.grapheme_start,
                "grapheme_start mismatch for {text:?}"
            );
            assert_eq!(
                fast.break_before, slow.break_before,
                "break_before mismatch for {text:?}"
            );
        }
    }
}
