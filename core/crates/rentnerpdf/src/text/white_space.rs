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

use super::StyledTextRun;
use super::style::WhiteSpaceCollapse;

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
    let mut start = 0;
    mapped.retain(|run| {
        let visible = run.end > start;
        start = run.end;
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
            }
            continue;
        }
        if matches!(
            c,
            '\r' | '\n' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        ) {
            emit(offset, '\n');
            pending_space = None;
            line_start = true;
            column = 0;
            continue;
        }
        if let Some(space) = pending_space.take() {
            emit(space, ' ');
            column += 1;
        }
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
}
