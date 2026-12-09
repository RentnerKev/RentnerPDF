//! White space processing.
//!
//! RentnerPDF currently applies CSS `white-space: pre-line` to every text
//! node: spaces and tabs collapse as in `normal`, but a line feed stays a
//! forced line break instead of becoming a space. The IR has no other way to
//! express a line break yet, and the interim layout already treated `\n` as
//! one. A later step can switch the default to `normal` once `<br>` and
//! `whitespace-*` classes exist.
//!
//! The output text is what the paragraph model, the PDF's ToUnicode/ActualText
//! and text extraction see.

use std::borrow::Cow;

use super::StyledTextRun;

fn needs_collapse(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut previous = b'\n';
    for (index, &byte) in bytes.iter().enumerate() {
        let changes = match byte {
            b' ' => matches!(previous, b' ' | b'\n'),
            b'\n' => previous == b' ',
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
    previous == b' '
}

/// Collapses spaces and tabs (CSS Text 3, §4.1.1) and normalizes forced breaks
/// to `\n`.
///
/// - CR LF, CR, NEL, VT, FF, LS (U+2028) and PS (U+2029) become `\n`; UAX #14
///   forces a break at all of them, whatever the `white-space` value.
/// - A run of spaces and tabs becomes one space; at the start of a line and
///   before a forced break it is removed, as is a trailing run at the end.
/// - Other white space (no-break spaces, ideographic space, …) is kept.
pub(crate) fn collapse(text: &str) -> Cow<'_, str> {
    if !needs_collapse(text) {
        return Cow::Borrowed(text);
    }
    let mut output = String::with_capacity(text.len());
    normalize(text, |_, c| output.push(c));
    Cow::Owned(output)
}

/// Applies the same policy across inline boundaries and maps the surviving
/// text back to its styles. A collapsed space keeps its first source style.
pub(super) fn collapse_runs<'a, 's>(
    text: &'a str,
    runs: &'a [StyledTextRun<'s>],
) -> (Cow<'a, str>, Cow<'a, [StyledTextRun<'s>]>) {
    if !needs_collapse(text) {
        return (Cow::Borrowed(text), Cow::Borrowed(runs));
    }
    let mut output = String::with_capacity(text.len());
    let mut mapped = runs.to_vec();
    let mut run = 0;
    normalize(text, |offset, c| {
        while run < runs.len() && runs[run].end <= offset {
            mapped[run].end = output.len();
            run += 1;
        }
        output.push(c);
    });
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

fn normalize(text: &str, mut emit: impl FnMut(usize, char)) {
    let mut pending_space = None;
    let mut line_start = true;
    let mut chars = text.char_indices().peekable();
    while let Some((offset, c)) = chars.next() {
        match c {
            '\r' | '\n' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                if c == '\r' && chars.peek().is_some_and(|&(_, next)| next == '\n') {
                    chars.next();
                }
                emit(offset, '\n');
                pending_space = None;
                line_start = true;
            }
            ' ' | '\t' => {
                if !line_start {
                    pending_space.get_or_insert(offset);
                }
            }
            _ => {
                if let Some(space) = pending_space.take() {
                    emit(space, ' ');
                }
                emit(offset, c);
                line_start = false;
            }
        }
    }
}
