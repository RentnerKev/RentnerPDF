//! White space processing (CSS Text 3, §4.1.1), per
//! [`WhiteSpaceCollapse`] of the paragraph or of each inline run.
//!
//! RentnerPDF's initial value is `pre-line`
//! ([`WhiteSpaceCollapse::PreserveBreaks`]): spaces and tabs collapse as in
//! `normal`, but a line feed stays a forced line break instead of becoming a
//! space, so a line feed in a `Text` starts a new line.
//!
//! The output text is what the paragraph model, the PDF's ToUnicode/ActualText
//! and text extraction see.

use std::borrow::Cow;

use super::style::WhiteSpaceCollapse;
use super::{RunBoundary, StyledTextRun};

/// Columns between tab stops, as the CSS initial `tab-size`.
const TAB_SIZE: usize = 8;

impl WhiteSpaceCollapse {
    fn collapses_spaces(self) -> bool {
        matches!(self, Self::Collapse | Self::PreserveBreaks)
    }
}

/// Whether [`normalize`] changes `text` in `mode`.
fn changes(text: &str, mode: WhiteSpaceCollapse) -> bool {
    let collapses = mode.collapses_spaces();
    let bytes = text.as_bytes();
    let mut previous = b'\n';
    for (index, &byte) in bytes.iter().enumerate() {
        let changes = match byte {
            b' ' => collapses && matches!(previous, b' ' | b'\n'),
            b'\n' => mode == WhiteSpaceCollapse::Collapse || (collapses && previous == b' '),
            b'\r' | b'\t' | 0x0b | 0x0c => true,
            0xc2 => bytes.get(index + 1) == Some(&0x85), // NEL
            0xe2 => matches!(bytes.get(index + 1..index + 3), Some([0x80, 0xa8 | 0xa9])),
            _ => false,
        };
        if changes {
            return true;
        }
        previous = byte;
    }
    collapses && previous == b' '
}

/// Processes the white space of `text` in `mode` and normalizes forced
/// breaks to `\n`.
///
/// - CR LF and CR become a line feed. A line feed is a forced break unless
///   `mode` collapses it into a space.
/// - VT, FF, NEL, LS (U+2028) and PS (U+2029) become `\n`; UAX #14 forces a
///   break at all of them, whatever the mode.
/// - A run of collapsible spaces and tabs becomes one space; at the start of
///   a line and before a forced break it is removed, as is a trailing run at
///   the end. Preserved tabs become spaces up to the next tab stop.
/// - Other white space (no-break spaces, ideographic space, …) is kept.
pub(crate) fn collapse(text: &str, mode: WhiteSpaceCollapse) -> Cow<'_, str> {
    if !changes(text, mode) {
        return Cow::Borrowed(text);
    }
    let mut output = String::with_capacity(text.len());
    normalize(text, |_| mode, |_, c| output.push(c));
    Cow::Owned(output)
}

/// Applies the same policy across inline boundaries, with the mode of each
/// run, and maps the surviving text back to its styles. A collapsed space
/// keeps its first source style. `root` applies after the last run.
pub(super) fn collapse_runs<'a, 's>(
    text: &'a str,
    root: WhiteSpaceCollapse,
    runs: &'a [StyledTextRun<'s>],
) -> (Cow<'a, str>, Cow<'a, [StyledTextRun<'s>]>) {
    let first = runs
        .first()
        .map_or(root, |run| run.style.white_space_collapse);
    if runs
        .iter()
        .all(|run| run.style.white_space_collapse == first)
        && !changes(text, first)
    {
        return (Cow::Borrowed(text), Cow::Borrowed(runs));
    }
    let mut output = String::with_capacity(text.len());
    let mut mapped = runs.to_vec();
    let mut run = 0;
    let mut mode_run = 0;
    normalize(
        text,
        |offset| {
            while mode_run < runs.len() && runs[mode_run].end <= offset {
                mode_run += 1;
            }
            runs.get(mode_run)
                .map_or(root, |run| run.style.white_space_collapse)
        },
        |offset, c| {
            while run < runs.len() && runs[run].end <= offset {
                mapped[run].end = output.len();
                run += 1;
            }
            output.push(c);
        },
    );
    for remaining in &mut mapped[run..] {
        remaining.end = output.len();
    }
    // A run whose text collapsed away leaves its neighbors adjacent. Their
    // nearest common ancestor is the shallowest of the ancestors at the
    // boundaries in between, all of which enclose the dropped runs.
    let mut start = 0;
    let mut dropped: Option<RunBoundary> = None;
    mapped.retain_mut(|run| {
        let visible = run.end > start;
        start = run.end;
        let shallowest = match dropped {
            Some(boundary) if boundary.depth <= run.boundary.depth => boundary,
            _ => run.boundary,
        };
        if visible {
            run.boundary = shallowest;
            dropped = None;
        } else {
            dropped = Some(shallowest);
        }
        visible
    });
    (Cow::Owned(output), Cow::Owned(mapped))
}

/// Emits the processed text with the source offset of each character.
/// Offsets never decrease; `mode` is asked once per source character, in
/// order.
fn normalize(
    text: &str,
    mut mode: impl FnMut(usize) -> WhiteSpaceCollapse,
    mut emit: impl FnMut(usize, char),
) {
    // A collapsible space that stays if more content follows on its line.
    let mut pending_space = None;
    // Whether the pending space holds a segment break.
    let mut pending_break = false;
    // The last character emitted on the current line.
    let mut previous = None;
    // Nothing emitted since the start or the last forced break.
    let mut line_start = true;
    // Characters since the last forced break, for tab stops.
    let mut column = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((offset, c)) = chars.next() {
        let mode = mode(offset);
        if c == '\r' && chars.peek().is_some_and(|&(_, next)| next == '\n') {
            chars.next();
        }
        let collapsible = match c {
            ' ' | '\t' => mode.collapses_spaces(),
            '\r' | '\n' => mode == WhiteSpaceCollapse::Collapse,
            _ => false,
        };
        if collapsible {
            if !line_start {
                pending_space.get_or_insert(offset);
                pending_break |= matches!(c, '\r' | '\n');
            }
            continue;
        }
        if matches!(
            c,
            '\r' | '\n' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        ) {
            emit(offset, '\n');
            pending_space = None;
            pending_break = false;
            previous = None;
            line_start = true;
            column = 0;
            continue;
        }
        if let Some(space) = pending_space.take()
            && !(pending_break && previous.is_some_and(|before| removes_segment_break(before, c)))
        {
            emit(space, ' ');
            column += 1;
        }
        pending_break = false;
        previous = Some(c);
        if c == '\t' {
            let width = TAB_SIZE - column % TAB_SIZE;
            for _ in 0..width {
                emit(offset, ' ');
            }
            column += width;
        } else {
            emit(offset, c);
            column += 1;
        }
        line_start = false;
    }
}

/// Whether a collapsible segment break between `before` and `after`
/// disappears instead of becoming a space: next to a zero-width space, or
/// between East Asian wide characters other than Hangul (CSS Text 3,
/// §4.1.2).
fn removes_segment_break(before: char, after: char) -> bool {
    before == '\u{200B}' || after == '\u{200B}' || (is_wide(before) && is_wide(after))
}

/// East Asian Width F, W or H in the East Asian blocks (UAX #11), without
/// Hangul and emoji.
fn is_wide(c: char) -> bool {
    matches!(
        u32::from(c),
        // Radicals, CJK symbols and punctuation; Hiragana, Katakana and
        // Bopomofo; Kanbun to CJK compatibility without enclosed Hangul.
        0x2E80..=0x303E
            | 0x3041..=0x312F
            | 0x3190..=0x31FF
            | 0x3220..=0x325F
            | 0x3280..=0x33FF
            // Ideographs, Yijing hexagrams, Yi and compatibility forms.
            | 0x3400..=0x4DBF
            | 0x4DC0..=0x4DFF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xF900..=0xFAFF
            // Vertical forms, CJK compatibility forms and small form variants.
            | 0xFE10..=0xFE19
            | 0xFE30..=0xFE6B
            // Fullwidth forms, halfwidth punctuation, Katakana and symbols.
            | 0xFF01..=0xFF9F
            | 0xFFE0..=0xFFEE
            // Ideographic symbols, Tangut, Khitan and Jurchen.
            | 0x16FE0..=0x18DFF
            | 0x18E00..=0x191D2
            // Kana supplements and Nüshu.
            | 0x1AFF0..=0x1B2FF
            // Tai Xuan Jing symbols and counting rod numerals.
            | 0x1D300..=0x1D356
            | 0x1D360..=0x1D376
            // Enclosed ideographic supplement.
            | 0x1F200..=0x1F2FF
            | 0x20000..=0x2FFFD
            | 0x30000..=0x3FFFD
    )
}

#[cfg(test)]
mod tests {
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
}
