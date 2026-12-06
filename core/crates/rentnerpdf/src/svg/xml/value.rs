use std::borrow::Cow;

use super::{Error, tokenizer::is_xml_char};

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
                .ok_or_else(|| Error::invalid(position, "unterminated XML reference"))?;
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

fn decode_reference(reference: &str, offset: usize) -> Result<char, Error> {
    match reference {
        "amp" => Ok('&'),
        "apos" => Ok('\''),
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "quot" => Ok('"'),
        reference => {
            let (digits, radix) = if let Some(hex) = reference.strip_prefix("#x") {
                (hex, 16)
            } else if let Some(decimal) = reference.strip_prefix('#') {
                (decimal, 10)
            } else {
                return Err(Error::invalid(offset, "unknown XML entity"));
            };
            if digits.starts_with('+') {
                return Err(Error::invalid(offset, "invalid XML character reference"));
            }
            u32::from_str_radix(digits, radix)
                .ok()
                .and_then(char::from_u32)
                .filter(|&character| is_xml_char(character))
                .ok_or_else(|| Error::invalid(offset, "invalid XML character reference"))
        }
    }
}
