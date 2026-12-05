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
    let mut pending_space = false;
    let mut line_start = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                push_break(&mut output, &mut pending_space, &mut line_start);
            }
            '\n' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                push_break(&mut output, &mut pending_space, &mut line_start);
            }
            ' ' | '\t' => pending_space = !line_start,
            _ => {
                if pending_space {
                    output.push(' ');
                    pending_space = false;
                }
                output.push(c);
                line_start = false;
            }
        }
    }
    Cow::Owned(output)
}

fn push_break(output: &mut String, pending_space: &mut bool, line_start: &mut bool) {
    output.push('\n');
    *pending_space = false;
    *line_start = true;
}
