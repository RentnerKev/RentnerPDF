//! The text of XML bytes, by their byte order mark or encoding declaration,
//! in UTF-8 without either. Labels and single-byte tables follow the
//! Encoding Standard of WHATWG, as browsers decode; bytes that are invalid
//! in the encoding are refused. The multi-byte encodings of Chinese,
//! Japanese and Korean are not supported.

use std::borrow::Cow;
use std::fmt;

use super::encodings::LABELS;

#[derive(Clone, Copy, Debug)]
pub(super) enum Encoding {
    Utf8,
    Utf16Be,
    Utf16Le,
    /// The characters of the bytes 0x80 to 0xFF; 0 for a byte without one.
    SingleByte(&'static [u16; 128]),
}

/// Why XML bytes have no text. Each case has the label of the encoding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum DecodeError {
    Unsupported(String),
    Invalid(String),
    Utf16WithoutByteOrderMark(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(label) => write!(formatter, "The encoding {label} is not supported"),
            Self::Invalid(label) => write!(formatter, "The XML is not valid {label}"),
            Self::Utf16WithoutByteOrderMark(label) => write!(
                formatter,
                "The XML declares {label} but has no byte order mark of it"
            ),
        }
    }
}

/// Decodes XML bytes; the text has no byte order mark.
pub(crate) fn decode(bytes: &[u8]) -> Result<Cow<'_, str>, DecodeError> {
    let (label, encoding) = match bytes {
        [0xEF, 0xBB, 0xBF, ..] => (Cow::Borrowed("utf-8"), Encoding::Utf8),
        [0xFE, 0xFF, ..] | [0x00, 0x3C, 0x00, 0x3F, ..] => {
            (Cow::Borrowed("utf-16be"), Encoding::Utf16Be)
        }
        [0xFF, 0xFE, ..] | [0x3C, 0x00, 0x3F, 0x00, ..] => {
            (Cow::Borrowed("utf-16le"), Encoding::Utf16Le)
        }
        _ => match declared(bytes) {
            None => (Cow::Borrowed("utf-8"), Encoding::Utf8),
            Some(label) => {
                let lowercase = label.to_ascii_lowercase();
                let encoding = LABELS
                    .binary_search_by(|(known, _)| known.cmp(&lowercase.as_str()))
                    .ok()
                    .and_then(|index| LABELS.get(index))
                    .map(|(_, encoding)| *encoding)
                    .ok_or_else(|| DecodeError::Unsupported(label.to_owned()))?;
                // The declaration was readable as ASCII: the bytes are no
                // UTF-16, whichever of its labels it names.
                if matches!(encoding, Encoding::Utf16Be | Encoding::Utf16Le) {
                    return Err(DecodeError::Utf16WithoutByteOrderMark(label.to_owned()));
                }
                (Cow::Owned(label.to_owned()), encoding)
            }
        },
    };
    let invalid = || DecodeError::Invalid(label.clone().into_owned());
    match encoding {
        Encoding::Utf8 => {
            let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            std::str::from_utf8(bytes)
                .map(Cow::Borrowed)
                .map_err(|_| invalid())
        }
        Encoding::Utf16Be => utf16(
            bytes.strip_prefix(&[0xFE, 0xFF]).unwrap_or(bytes),
            u16::from_be_bytes,
        )
        .ok_or_else(invalid),
        Encoding::Utf16Le => utf16(
            bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes),
            u16::from_le_bytes,
        )
        .ok_or_else(invalid),
        Encoding::SingleByte(table) => single_byte(bytes, table).ok_or_else(invalid),
    }
}

/// The encoding that a declaration at the start of `bytes` names, if any.
/// The declaration may be of any length: white space in it is unbounded.
fn declared(bytes: &[u8]) -> Option<&str> {
    let rest = bytes.strip_prefix(b"<?xml")?;
    if !rest.first().is_some_and(|&byte| is_space(byte)) {
        return None;
    }
    // Only up to the end of the declaration, like `[^>]*?` would.
    let end = rest
        .iter()
        .position(|&byte| byte == b'>')
        .unwrap_or(rest.len());
    let rest = &rest[..end];
    let mut from = 0;
    while let Some(found) = find(&rest[from..], b"encoding") {
        let start = from + found + b"encoding".len();
        if let Some(label) = quoted_label(&rest[start..]) {
            return Some(label);
        }
        from = start;
    }
    None
}

/// `= "label"` with optional white space around `=`.
fn quoted_label(bytes: &[u8]) -> Option<&str> {
    let bytes = trim_start(bytes).strip_prefix(b"=")?;
    let bytes = trim_start(bytes);
    let (&quote, bytes) = bytes.split_first()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let end = bytes.iter().position(|&byte| byte == quote)?;
    let label = &bytes[..end];
    let (&first, rest) = label.split_first()?;
    let valid = first.is_ascii_alphabetic()
        && rest
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'));
    valid.then(|| std::str::from_utf8(label).ok()).flatten()
}

fn trim_start(bytes: &[u8]) -> &[u8] {
    let space = bytes.iter().take_while(|&&byte| is_space(byte)).count();
    &bytes[space..]
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Option<Cow<'static, str>> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let units = pairs.iter().map(|pair| unit(*pair));
    let mut text = String::new();
    text.try_reserve(bytes.len() / 2).ok()?;
    for character in char::decode_utf16(units) {
        text.push(character.ok()?);
    }
    Some(Cow::Owned(text))
}

fn single_byte<'a>(bytes: &'a [u8], table: &[u16; 128]) -> Option<Cow<'a, str>> {
    if bytes.is_ascii() {
        return std::str::from_utf8(bytes).ok().map(Cow::Borrowed);
    }
    let mut text = String::new();
    text.try_reserve(bytes.len()).ok()?;
    for &byte in bytes {
        if byte.is_ascii() {
            text.push(char::from(byte));
        } else {
            let code = table.get(usize::from(byte - 0x80)).copied().unwrap_or(0);
            if code == 0 {
                return None;
            }
            text.push(char::from_u32(u32::from(code))?);
        }
    }
    Some(Cow::Owned(text))
}
