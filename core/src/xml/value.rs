use std::borrow::Cow;

use super::error::{Error, Syntax};
use super::tokenizer::is_xml_char;
use crate::xml_name::{is_name_char, is_name_start};

#[derive(Clone, Copy)]
pub(super) enum ValueKind {
    Text,
    Cdata,
    Attribute,
}

impl ValueKind {
    pub(super) fn normalizes(self, byte: u8) -> bool {
        match self {
            Self::Text => matches!(byte, b'&' | b'\r'),
            Self::Cdata => byte == b'\r',
            Self::Attribute => matches!(byte, b'&' | b'\r' | b'\n' | b'\t'),
        }
    }
}

/// A lexically checked value, with its first character requiring XML
/// normalization recorded while the tokenizer was looking for its end.
#[derive(Debug)]
pub(super) struct RawValue<'input> {
    pub(super) raw: &'input str,
    pub(super) offset: usize,
    pub(super) first_normalization: Option<usize>,
}

pub(super) fn normalize(value: RawValue<'_>, kind: ValueKind) -> Result<Cow<'_, str>, Error> {
    let RawValue {
        raw,
        offset,
        first_normalization,
    } = value;
    let Some(mut index) = first_normalization else {
        return Ok(Cow::Borrowed(raw));
    };
    let mut value = String::with_capacity(raw.len());
    let mut tail = raw;
    loop {
        let (prefix, rest) = tail.split_at(index);
        value.push_str(prefix);
        let (c, after) = rest.split_at(1);
        if c == "&" {
            let position = offset + (raw.len() - rest.len());
            let (reference, after_reference) = after
                .split_once(';')
                .ok_or_else(|| Error::syntax(position, Syntax::ExpectedReference))?;
            value.push(decode_reference(reference, position)?);
            tail = after_reference;
        } else {
            tail = if c == "\r" {
                after.strip_prefix('\n').unwrap_or(after)
            } else {
                after
            };
            // Literal attribute whitespace becomes a space. References,
            // including numeric whitespace references, retain their values.
            value.push(match kind {
                ValueKind::Attribute => ' ',
                ValueKind::Text | ValueKind::Cdata => '\n',
            });
        }
        let Some(next) = tail.bytes().position(|byte| kind.normalizes(byte)) else {
            value.push_str(tail);
            return Ok(Cow::Owned(value));
        };
        index = next;
    }
}

/// The character of `reference`, the text between `&` at `offset` and `;`.
fn decode_reference(reference: &str, offset: usize) -> Result<char, Error> {
    let name = offset + 1..offset + 1 + reference.len();
    match reference {
        "amp" => return Ok('&'),
        "apos" => return Ok('\''),
        "lt" => return Ok('<'),
        "gt" => return Ok('>'),
        "quot" => return Ok('"'),
        _ => {}
    }
    let (digits, radix) = if let Some(hex) = reference.strip_prefix("#x") {
        (hex, 16)
    } else if let Some(decimal) = reference.strip_prefix('#') {
        (decimal, 10)
    } else if is_ncname(reference) {
        return Err(Error::syntax(offset, Syntax::UnknownEntity(name)));
    } else {
        return Err(Error::syntax(offset, Syntax::ExpectedReference));
    };
    if digits.is_empty() || !digits.chars().all(|digit| digit.is_digit(radix)) {
        return Err(Error::syntax(offset, Syntax::ExpectedReference));
    }
    // Digits beyond `u32` name no character either.
    u32::from_str_radix(digits, radix)
        .ok()
        .and_then(char::from_u32)
        .filter(|&character| is_xml_char(character))
        .ok_or_else(|| {
            Error::syntax(
                offset,
                Syntax::InvalidCharacterReference(offset..name.end + 1),
            )
        })
}

fn is_ncname(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(is_name_start) && chars.all(is_name_char)
}
