//! Per-character text analysis: bidi levels (UAX #9), scripts (UAX #24),
//! grapheme clusters (UAX #29) and line break opportunities (UAX #14).
//!
//! Native and WebAssembly use the same break rules. The default
//! `line-break-dictionaries` feature supplies dictionary breaks within Thai,
//! Lao, Khmer and Myanmar text. Without the feature, only the rule-based
//! breaks and transitions between scripts are available.

use std::ops::Range;

use super::StyledTextRun;
use super::bidi::{is_ascii_paragraph_separator, resolve_levels};
use super::segmentation::{WordCharacter, grapheme_boundaries, line_boundaries, word_character};
use super::style::{ParagraphStyle, TextDirection, TextWrapMode};
use super::unicode::{self, Category};
use crate::ir::WordBreak;

/// ISO 15924 tag of a script, for example `Latn`.
pub(crate) type ScriptTag = [u8; 4];

pub(crate) const COMMON: ScriptTag = *b"Zyyy";
const INHERITED: ScriptTag = *b"Zinh";
const UNKNOWN: ScriptTag = *b"Zzzz";

/// A bidi paragraph: forced breaks (`\n`) separate them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BidiParagraph {
    /// Byte range in the text, including the closing `\n`.
    pub(crate) text: Range<usize>,
    /// Paragraph embedding level; odd is right-to-left.
    pub(crate) level: u8,
}

/// Analysis of one text; every per-character vector has one entry per `char`.
/// The vectors are reused between paragraphs.
#[derive(Default)]
pub(crate) struct Analysis {
    pub(crate) ascii: bool,
    pub(crate) chars: Vec<char>,
    /// Byte offset of each character, plus the text length as sentinel.
    pub(crate) offsets: Vec<usize>,
    pub(crate) levels: Vec<u8>,
    /// Resolved script; Common and Inherited characters take their
    /// neighbor's script.
    pub(crate) scripts: Vec<ScriptTag>,
    pub(crate) grapheme_start: Vec<bool>,
    /// UAX #14 soft wrap opportunity before the character; the mandatory
    /// break after a forced break is not one.
    pub(crate) break_before: Vec<bool>,
    /// Whether `text-wrap-mode: nowrap` suppresses every soft wrap before
    /// the character; empty when the text may wrap everywhere.
    no_wrap_before: Vec<bool>,
    pub(crate) paragraphs: Vec<BidiParagraph>,
}

impl Analysis {
    pub(crate) fn analyze(&mut self, text: &str, direction: TextDirection) {
        self.ascii = text.is_ascii();
        self.chars.clear();
        self.offsets.clear();
        self.no_wrap_before.clear();
        if self.ascii {
            let bytes = text.as_bytes();
            self.chars.extend(bytes.iter().copied().map(char::from));
            self.offsets.extend(0..=bytes.len());
            self.analyze_ascii(bytes, direction);
        } else {
            let mut simple_ltr = direction != TextDirection::Rtl;
            let mut has_latin = false;
            for (offset, c) in text.char_indices() {
                self.chars.push(c);
                self.offsets.push(offset);
                if simple_ltr {
                    if is_simple_latin_letter(c) {
                        has_latin = true;
                    } else if !is_simple_common_char(c) {
                        simple_ltr = false;
                    }
                }
            }
            self.offsets.push(text.len());
            if simple_ltr {
                self.analyze_simple_ltr(has_latin);
            } else {
                self.analyze_bidi(direction);
                self.analyze_scripts();
                self.analyze_graphemes(text);
            }
        }
        self.analyze_line_breaks(text);
    }

    pub(super) fn apply_word_break(&mut self, mode: WordBreak) {
        if mode == WordBreak::Normal {
            return;
        }
        let mut left = WordCharacter::Other;
        for (index, &starts_grapheme) in self.grapheme_start.iter().enumerate() {
            if !starts_grapheme {
                continue;
            }
            let right = word_character(self.chars[index]);
            if left != WordCharacter::Other && right != WordCharacter::Other {
                match mode {
                    WordBreak::BreakAll
                        if right != WordCharacter::NonStartingLetter
                            && self.chars[index - 1] != '\u{200D}' =>
                    {
                        self.break_before[index] = true;
                    }
                    WordBreak::KeepAll
                        if (left, right)
                            != (WordCharacter::Dictionary, WordCharacter::Dictionary) =>
                    {
                        self.break_before[index] = false;
                    }
                    _ => {}
                }
            }
            left = right;
        }
    }

    /// Records where `text-wrap-mode: nowrap` suppresses soft wraps: within
    /// a run that does not wrap and at the start of a run whose nearest
    /// common ancestor with its predecessor does not wrap. Without inline
    /// runs, `style` applies to the whole text.
    pub(super) fn apply_text_wrap(&mut self, style: &ParagraphStyle, runs: &[StyledTextRun<'_>]) {
        let wraps = |style: &ParagraphStyle| style.text_wrap_mode == TextWrapMode::Wrap;
        if wraps(style) && runs.iter().all(|run| wraps(run.style)) {
            return;
        }
        let count = self.chars.len();
        if runs.is_empty() {
            self.no_wrap_before.resize(count, true);
            return;
        }
        self.no_wrap_before.reserve(count);
        let (mut run, mut run_start) = (0, 0);
        for &offset in &self.offsets[..count] {
            while run < runs.len() && runs[run].end <= offset {
                run_start = runs[run].end;
                run += 1;
            }
            let wraps = runs.get(run).map_or(wraps(style), |current| {
                if offset == run_start && offset > 0 {
                    current.boundary.wraps
                } else {
                    wraps(current.style)
                }
            });
            self.no_wrap_before.push(!wraps);
        }
    }

    /// Whether any character in the paragraph suppresses soft wrapping.
    pub(super) fn has_no_wrap(&self) -> bool {
        !self.no_wrap_before.is_empty()
    }

    /// Whether white space allows a soft wrap anywhere in the text.
    pub(super) fn wraps_anywhere(&self) -> bool {
        self.no_wrap_before.is_empty() || self.no_wrap_before.contains(&false)
    }

    /// Whether white space allows a soft wrap before character `index`.
    pub(super) fn wraps_before(&self, index: usize) -> bool {
        !self.no_wrap_before.get(index).copied().unwrap_or(false)
    }

    /// Whether white space allows a soft wrap at byte `offset`.
    pub(super) fn wraps_at(&self, offset: usize) -> bool {
        self.no_wrap_before.is_empty()
            || self
                .char_at(offset)
                .is_none_or(|index| self.wraps_before(index))
    }

    fn analyze_ascii(&mut self, bytes: &[u8], direction: TextDirection) {
        let count = bytes.len();
        if direction == TextDirection::Rtl {
            self.analyze_bidi(direction);
        } else {
            self.levels.clear();
            self.levels.resize(count, 0);
            self.paragraphs.clear();
            let mut start = 0;
            for (index, &byte) in bytes.iter().enumerate() {
                if is_ascii_paragraph_separator(byte) {
                    let end = index + 1;
                    self.paragraphs.push(BidiParagraph {
                        text: start..end,
                        level: 0,
                    });
                    start = end;
                }
            }
            if start < count {
                self.paragraphs.push(BidiParagraph {
                    text: start..count,
                    level: 0,
                });
            }
        }

        // Every Common character inherits the one possible real ASCII
        // script, even before the first letter or across a paragraph break.
        let script = if bytes.iter().any(u8::is_ascii_alphabetic) {
            *b"Latn"
        } else {
            COMMON
        };
        self.scripts.clear();
        self.scripts.resize(count, script);

        self.grapheme_start.clear();
        self.grapheme_start.resize(count, true);
        if bytes.contains(&b'\r') {
            for (index, pair) in bytes.windows(2).enumerate() {
                if pair == b"\r\n" {
                    self.grapheme_start[index + 1] = false;
                }
            }
        }
    }

    /// Fast analysis for LTR text containing only printable ASCII (plus `\n`
    /// and `\t`), non-soft-hyphen Latin-1 Supplement, and common European
    /// currency/punctuation (`€`, dashes, curly quotes, ellipsis): every
    /// character is a standalone grapheme with bidi level 0 and either `Latn`
    /// or `Zyyy` script.
    fn analyze_simple_ltr(&mut self, has_latin: bool) {
        let count = self.chars.len();
        self.levels.clear();
        self.levels.resize(count, 0);
        self.paragraphs.clear();
        let mut start = 0;
        for (index, &c) in self.chars.iter().enumerate() {
            if c == '\n' {
                let end = self.offsets[index + 1];
                self.paragraphs.push(BidiParagraph {
                    text: start..end,
                    level: 0,
                });
                start = end;
            }
        }
        let total = self.offsets[count];
        if start < total {
            self.paragraphs.push(BidiParagraph {
                text: start..total,
                level: 0,
            });
        }
        let script = if has_latin { *b"Latn" } else { COMMON };
        self.scripts.clear();
        self.scripts.resize(count, script);
        self.grapheme_start.clear();
        self.grapheme_start.resize(count, true);
    }

    /// Index of the character starting at byte `offset`, if any.
    pub(crate) fn char_at(&self, offset: usize) -> Option<usize> {
        if self.ascii {
            return (offset < self.chars.len()).then_some(offset);
        }
        self.offsets[..self.chars.len()].binary_search(&offset).ok()
    }

    pub(super) fn is_grapheme_boundary(&self, offset: usize) -> bool {
        self.offsets.last() == Some(&offset)
            || self
                .char_at(offset)
                .is_some_and(|index| self.grapheme_start[index])
    }

    /// A safe inter-cluster gap can also take extra space. The preceding
    /// shaped cluster must contain its entire last grapheme.
    pub(super) fn expansion_gap_before(&self, index: usize, previous_text_start: usize) -> bool {
        let script = &self.scripts[index];
        let thai = cfg!(feature = "line-break-dictionaries") && script == b"Thai";
        if index == 0
            || !(thai || matches!(script, b"Hani" | b"Hira" | b"Kana"))
            || !self.break_before[index]
            || !self.grapheme_start[index]
            || self.levels[index] % 2 == 1
            || self.levels[index - 1] != self.levels[index]
        {
            return false;
        }
        let Some(previous) = self.grapheme_start[..index]
            .iter()
            .rposition(|&start| start)
        else {
            return false;
        };
        if self.offsets[previous] < previous_text_start {
            return false;
        }
        if thai {
            return self.thai_gap(previous, index);
        }
        let letter = |c| {
            matches!(&unicode::script(c), b"Hani" | b"Hira" | b"Kana")
                && unicode::category(c) == Category::OtherLetter
        };
        letter(self.chars[index])
            && letter(self.chars[previous])
            && self.chars[previous + 1..index]
                .iter()
                .all(|&c| unicode::category(c).is_mark())
    }

    /// Dictionary line opportunities narrow the set of Thai spacing positions.
    /// They also include fallback offsets, so keep written vowel sequences intact.
    fn thai_gap(&self, previous: usize, index: usize) -> bool {
        let right = self.chars[index];
        let starts_letter = thai_base(right)
            || (matches!(right, '\u{0e40}'..='\u{0e44}')
                && self.chars.get(index + 1).copied().is_some_and(thai_base));
        if !starts_letter {
            return false;
        }

        let left = self.chars[previous];
        let follows_base = thai_base(left)
            || (thai_following_vowel(left)
                && self.chars[..previous]
                    .iter()
                    .rev()
                    .copied()
                    .find(|&c| !thai_mark(c) && !thai_following_vowel(c))
                    .is_some_and(thai_base));

        follows_base
            && self.chars[previous + 1..index]
                .iter()
                .all(|&c| thai_mark(c) || c == '\u{0e33}')
    }

    fn analyze_bidi(&mut self, direction: TextDirection) {
        let paragraphs = resolve_levels(&self.chars, direction, &mut self.levels);
        self.paragraphs.clear();
        self.paragraphs
            .extend(paragraphs.into_iter().map(|(chars, level)| BidiParagraph {
                text: self.offsets[chars.start]..self.offsets[chars.end],
                level,
            }));
    }

    fn analyze_scripts(&mut self) {
        self.scripts.clear();
        self.scripts
            .extend(self.chars.iter().copied().map(unicode::script));
        // Common, Inherited and Unknown characters take the previous script;
        // leading ones take the first real script of the text.
        let is_real = |tag: &ScriptTag| ![COMMON, INHERITED, UNKNOWN].contains(tag);
        let mut previous = self.scripts.iter().copied().find(is_real).unwrap_or(COMMON);
        for tag in &mut self.scripts {
            if is_real(tag) {
                previous = *tag;
            } else {
                *tag = previous;
            }
        }
    }

    fn analyze_graphemes(&mut self, text: &str) {
        let count = self.chars.len();
        let offsets = &self.offsets[..count];
        self.grapheme_start.clear();
        self.grapheme_start.resize(count, false);
        for index in boundary_chars(offsets, grapheme_boundaries(text)) {
            self.grapheme_start[index] = true;
        }
    }

    fn analyze_line_breaks(&mut self, text: &str) {
        let count = self.chars.len();
        self.break_before.clear();
        self.break_before.resize(count, false);
        // Only soft wrap opportunities: the boundary after a forced break is
        // mandatory and handled by the forced break itself.
        let mut mark_soft = |index: usize| {
            if index > 0 && self.chars[index - 1] != '\n' {
                self.break_before[index] = true;
            }
        };
        let breaks = line_boundaries(text);
        if self.ascii {
            // ASCII offsets are already character indices.
            breaks
                .take_while(|&index| index < count)
                .for_each(mark_soft);
        } else {
            boundary_chars(&self.offsets[..count], breaks).for_each(&mut mark_soft);
        }
    }
}

fn is_simple_latin_letter(c: char) -> bool {
    matches!(
        c,
        'A'..='Z'
            | 'a'..='z'
            | '\u{00AA}'
            | '\u{00BA}'
            | '\u{00C0}'..='\u{00D6}'
            | '\u{00D8}'..='\u{00F6}'
            | '\u{00F8}'..='\u{00FF}'
    )
}

fn is_simple_common_char(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | ' '..='@'
            | '['..='`'
            | '{'..='~'
            | '\u{00A0}'..='\u{00A9}'
            | '\u{00AB}'..='\u{00AC}'
            | '\u{00AE}'..='\u{00B9}'
            | '\u{00BB}'..='\u{00BF}'
            | '\u{00D7}'
            | '\u{00F7}'
            | '\u{2013}'
            | '\u{2014}'
            | '\u{2018}'
            | '\u{2019}'
            | '\u{201A}'
            | '\u{201C}'
            | '\u{201D}'
            | '\u{201E}'
            | '\u{2026}'
            | '\u{20AC}'
    )
}

/// Thai consonants and the vocalics RU and LU, before punctuation.
fn thai_base(c: char) -> bool {
    matches!(c, '\u{0e01}'..='\u{0e2e}')
}

/// Vowels which follow a base in source order but have their own advance.
fn thai_following_vowel(c: char) -> bool {
    matches!(c, '\u{0e30}' | '\u{0e32}' | '\u{0e33}' | '\u{0e45}')
}

fn thai_mark(c: char) -> bool {
    matches!(c, '\u{0e31}' | '\u{0e34}'..='\u{0e3a}' | '\u{0e47}'..='\u{0e4e}')
}

/// Matches ascending byte offsets to character indices in one pass.
fn boundary_chars(
    offsets: &[usize],
    boundaries: impl Iterator<Item = usize>,
) -> impl Iterator<Item = usize> {
    let mut index = 0;
    boundaries.filter_map(move |boundary| {
        while offsets.get(index).is_some_and(|&offset| offset < boundary) {
            index += 1;
        }
        (offsets.get(index) == Some(&boundary)).then_some(index)
    })
}

#[cfg(test)]
mod tests {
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
}
