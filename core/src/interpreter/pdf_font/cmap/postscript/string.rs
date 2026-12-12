//! PostScript strings: literal `(...)`, hexadecimal `<...>` and ASCII base-85 `<~...~>`.

use crate::interpreter::syntax::filter::ascii_hex::decode_hex_digit;
use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::trivia::{is_eol_character, is_white_space_character};

/// A string token, still encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::interpreter::pdf_font::cmap) enum PsString<'a> {
    /// The bytes between the parentheses of a literal string.
    Literal(&'a [u8]),
    /// The bytes between the angle brackets of a hexadecimal string.
    Hex(&'a [u8]),
    /// The bytes between `<~` and `~>` of an ASCII base-85 string.
    Ascii85(&'a [u8]),
}

impl PsString<'_> {
    /// Decode the string into `out`, replacing its contents; `None` if it is malformed.
    pub(in crate::interpreter::pdf_font::cmap) fn decode_into(
        &self,
        out: &mut Vec<u8>,
    ) -> Option<()> {
        out.clear();

        match *self {
            Self::Literal(data) => decode_literal(data, out),
            Self::Hex(data) => decode_hex(data, out),
            Self::Ascii85(data) => decode_ascii85(data, out),
        }
    }

    /// Decode the string; `None` if it is malformed.
    pub(in crate::interpreter::pdf_font::cmap) fn decode(&self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        self.decode_into(&mut out)?;

        Some(out)
    }
}

/// Read a literal string with balanced parentheses and return its body.
pub(super) fn read_literal<'a>(r: &mut Reader<'a>) -> Option<&'a [u8]> {
    r.forward_tag(b"(")?;
    let start = r.offset();
    let mut depth = 1_usize;

    while depth > 0 {
        match r.read_byte()? {
            b'\\' => {
                r.read_byte()?;
            }
            b'(' => depth += 1,
            b')' => depth -= 1,
            _ => {}
        }
    }

    r.range(start..r.offset() - 1)
}

/// Read a hexadecimal string up to the first `>` and return its body.
pub(super) fn read_hex<'a>(r: &mut Reader<'a>) -> Option<&'a [u8]> {
    r.forward_tag(b"<")?;
    let start = r.offset();

    while r.read_byte()? != b'>' {}

    r.range(start..r.offset() - 1)
}

/// Read an ASCII base-85 string up to the first `~`, which must be followed by `>`, and
/// return its body.
pub(super) fn read_ascii85<'a>(r: &mut Reader<'a>) -> Option<&'a [u8]> {
    r.forward_tag(b"<~")?;
    let start = r.offset();

    while r.read_byte()? != b'~' {}

    let end = r.offset() - 1;
    r.forward_tag(b">")?;

    r.range(start..end)
}

/// Decode the body of a literal string.
///
/// Two details follow Hayro rather than the PostScript Language Reference (3rd ed.,
/// 3.2.2), so that both decode every string the same way: a run of end-of-line
/// characters, such as `\r\n\r`, reads as one line feed where the reference reads one
/// per end-of-line marker, and a backslash skips the whole run instead of one marker.
/// CMaps write their codes and destinations as hexadecimal strings, so this does not
/// change any mapping in practice. Octal escapes are in [`read_octal_escape`].
fn decode_literal(data: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let mut r = Reader::new(data);

    while let Some(byte) = r.read_byte() {
        match byte {
            b'\\' => match r.read_byte()? {
                digit @ b'0'..=b'7' => out.extend(read_octal_escape(&mut r, digit)),
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'b' => out.push(0x08),
                b'f' => out.push(0x0C),
                // A backslash before end-of-line markers joins the lines.
                b'\n' | b'\r' => r.forward_while(is_eol_character),
                // `\(`, `\)`, `\\` and unknown escapes stand for the character itself.
                other => out.push(other),
            },
            // End-of-line markers without a backslash read as one line feed.
            b'\n' | b'\r' => {
                out.push(b'\n');
                r.forward_while(is_eol_character);
            }
            other => out.push(other),
        }
    }

    Some(())
}

/// Read up to two more digits of an octal escape that starts with `first`. Values above
/// 255 produce no byte, as in Hayro and in the literal strings of the PDF syntax
/// (`crate::interpreter::syntax`); the PostScript reference keeps the low eight bits instead.
fn read_octal_escape(r: &mut Reader<'_>, first: u8) -> Option<u8> {
    let mut value = u16::from(first - b'0');

    for _ in 0..2 {
        match r.peek_byte() {
            Some(digit @ b'0'..=b'7') => {
                r.forward();
                value = value * 8 + u16::from(digit - b'0');
            }
            _ => break,
        }
    }

    u8::try_from(value).ok()
}

/// Decode hexadecimal digits, ignoring white space; an odd final digit is padded with 0.
fn decode_hex(data: &[u8], out: &mut Vec<u8>) -> Option<()> {
    out.reserve(data.len().div_ceil(2));
    let mut digits = data
        .iter()
        .copied()
        .filter(|&b| !is_white_space_character(b));

    while let Some(high) = digits.next() {
        let high = decode_hex_digit(high)?;
        let low = match digits.next() {
            Some(low) => decode_hex_digit(low)?,
            None => 0,
        };

        out.push(high << 4 | low);
    }

    Some(())
}

/// Decode ASCII base-85 data, ignoring white space. The data ends before the `~` of the
/// end marker.
///
/// A `z` inside a group, an error by the PostScript reference, ends the partial group
/// and then stands for four zero bytes: Hayro and the `ASCII85Decode` filters of
/// `pdf` accept it the same way.
fn decode_ascii85(data: &[u8], out: &mut Vec<u8>) -> Option<()> {
    // Five digits make four bytes; dividing first cannot overflow.
    out.reserve(data.len() / 5 * 4);
    let mut group = [0_u8; 5];
    let mut len = 0;

    for byte in data
        .iter()
        .copied()
        .filter(|&b| !is_white_space_character(b))
    {
        match byte {
            b'!'..=b'u' => {
                group[len] = byte;
                len += 1;

                if len == group.len() {
                    decode_ascii85_group(&group, out)?;
                    len = 0;
                }
            }
            // `z` stands for four zero bytes between groups.
            b'z' => {
                decode_ascii85_group(&group[..len], out)?;
                len = 0;
                out.extend_from_slice(&[0; 4]);
            }
            _ => return None,
        }
    }

    // A partial final group is accepted (see PDFBOX-5910).
    decode_ascii85_group(&group[..len], out)
}

/// Decode a group of up to five base-85 digits. A partial group is padded with `u` and
/// yields one byte less than it has digits; a single digit is invalid.
fn decode_ascii85_group(group: &[u8], out: &mut Vec<u8>) -> Option<()> {
    match group.len() {
        0 => return Some(()),
        1 => return None,
        _ => {}
    }

    let mut value = 0_u32;
    for index in 0..5 {
        let digit = group.get(index).copied().unwrap_or(b'u') - b'!';
        value = value.checked_mul(85)?.checked_add(u32::from(digit))?;
    }

    out.extend_from_slice(&value.to_be_bytes()[..group.len() - 1]);

    Some(())
}
