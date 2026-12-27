use std::borrow::Cow;

use super::{ReadError, Reader};

const STRING_EOF: &str = "EOF while parsing a string";
const CONTROL_CHARACTER: &str = "control character (\\u0000-\\u001F) found while parsing a string";
const INVALID_UNICODE: &str = "invalid unicode code point";
const LONE_SURROGATE: &str = "lone leading surrogate in hex escape";

enum Escape {
    Byte(u8),
    CodeUnit(u16),
}

impl<'a> Reader<'a> {
    pub(crate) fn string(&mut self) -> Result<Cow<'a, str>, ReadError> {
        self.skip_ws();
        let start = self.offset;
        if self.input.get(start) != Some(&b'"') {
            return Err(self.expected("a string"));
        }

        let mut cursor = *self;
        cursor.offset = start + 1;
        let mut decoded = Vec::new();
        loop {
            let start = cursor.offset;
            let (end, marker) = cursor.string_boundary()?;
            let literal = &cursor.input[start..end];
            cursor.offset = end + 1;
            match marker {
                b'"' => {
                    // Legacy diagnostics use the decoded length for this column.
                    let text = if decoded.is_empty() {
                        Cow::Borrowed(if let Some(text) = cursor.utf8 {
                            &text[start..end]
                        } else {
                            std::str::from_utf8(literal).map_err(|error| {
                                string_error(
                                    INVALID_UNICODE,
                                    cursor.offset - literal.len() + error.valid_up_to(),
                                )
                            })?
                        })
                    } else {
                        decoded.extend_from_slice(literal);
                        Cow::Owned(String::from_utf8(decoded).map_err(|error| {
                            string_error(
                                INVALID_UNICODE,
                                cursor.offset - error.as_bytes().len()
                                    + error.utf8_error().valid_up_to(),
                            )
                        })?)
                    };
                    self.offset = cursor.offset;
                    return Ok(text);
                }
                b'\\' => {
                    decoded.extend_from_slice(literal);
                    match cursor.string_escape()? {
                        Escape::Byte(byte) => decoded.push(byte),
                        Escape::CodeUnit(unit) => {
                            let character = cursor.unicode_character(unit)?;
                            decoded
                                .extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
                        }
                    }
                }
                _ => return Err(string_error(CONTROL_CHARACTER, cursor.offset)),
            }
        }
    }

    /// Scan a raw string as part of a raw JSON value. The raw value reader
    /// validates UTF-8 once the entire value has been scanned.
    pub(super) fn skip_string<const CHECKED: bool>(&mut self) -> Result<(), ReadError> {
        self.skip_ws();
        let start = self.offset;
        debug_assert_eq!(self.input.get(start), Some(&b'"'));
        self.offset = start + 1;
        loop {
            let (end, marker) = self.string_boundary()?;
            match marker {
                b'"' => {
                    self.offset = end + 1;
                    return Ok(());
                }
                b'\\' => {
                    self.offset = end + 1;
                    let escape = self.string_escape()?;
                    if CHECKED && let Escape::CodeUnit(unit) = escape {
                        self.unicode_character(unit)?;
                    }
                }
                _ => return Err(string_error(CONTROL_CHARACTER, end)),
            }
        }
    }

    fn string_boundary(&self) -> Result<(usize, u8), ReadError> {
        const ONES: u64 = 0x0101_0101_0101_0101;
        const HIGH_BITS: u64 = ONES * 0x80;
        fn matching(word: u64, byte: u8) -> u64 {
            let different = word ^ (ONES * u64::from(byte));
            different.wrapping_sub(ONES) & !different & HIGH_BITS
        }

        let rest = &self.input[self.offset..];
        let (words, tail) = rest.as_chunks::<8>();
        for (index, word) in words.iter().enumerate() {
            let word = u64::from_le_bytes(*word);
            // These additions fit within each byte lane.
            let controls = !((word & !HIGH_BITS) + ONES * 0x60) & !word & HIGH_BITS;
            let hit = matching(word, b'"') | matching(word, b'\\') | controls;
            if hit != 0 {
                // A borrow can flag a later lane, so use only the first hit.
                let end = index * 8 + hit.trailing_zeros() as usize / 8;
                return Ok((self.offset + end, rest[end]));
            }
        }
        let end = tail
            .iter()
            .position(|&byte| matches!(byte, b'"' | b'\\' | 0..=0x1f))
            .ok_or_else(|| string_error(STRING_EOF, self.input.len()))?;
        Ok((self.offset + words.len() * 8 + end, tail[end]))
    }

    fn string_escape(&mut self) -> Result<Escape, ReadError> {
        let byte = match self.string_byte()? {
            byte @ (b'"' | b'\\' | b'/') => byte,
            b'b' => 0x08,
            b'f' => 0x0c,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'u' => return self.hex_code_unit().map(Escape::CodeUnit),
            _ => return Err(string_error("invalid escape", self.offset)),
        };
        Ok(Escape::Byte(byte))
    }

    fn string_byte(&mut self) -> Result<u8, ReadError> {
        let byte = self
            .input
            .get(self.offset)
            .copied()
            .ok_or_else(|| string_error(STRING_EOF, self.offset))?;
        self.offset += 1;
        Ok(byte)
    }

    fn hex_code_unit(&mut self) -> Result<u16, ReadError> {
        let Some(digits) = self.input[self.offset..].first_chunk::<4>() else {
            return Err(string_error(STRING_EOF, self.input.len()));
        };
        self.offset += digits.len();

        let mut unit = 0;
        for &digit in digits {
            let value = match digit {
                b'0'..=b'9' => digit - b'0',
                b'a'..=b'f' => digit - b'a' + 10,
                b'A'..=b'F' => digit - b'A' + 10,
                _ => return Err(string_error("invalid escape", self.offset)),
            };
            unit = (unit << 4) | u16::from(value);
        }
        Ok(unit)
    }

    fn unicode_character(&mut self, unit: u16) -> Result<char, ReadError> {
        let scalar = match unit {
            0xd800..=0xdbff => {
                if self.string_byte()? != b'\\' || self.string_byte()? != b'u' {
                    return Err(string_error("unexpected end of hex escape", self.offset));
                }
                let trailing = self.hex_code_unit()?;
                if !(0xdc00..=0xdfff).contains(&trailing) {
                    return Err(string_error(LONE_SURROGATE, self.offset));
                }
                0x1_0000 + (u32::from(unit - 0xd800) << 10) + u32::from(trailing - 0xdc00)
            }
            0xdc00..=0xdfff => return Err(string_error(LONE_SURROGATE, self.offset)),
            _ => u32::from(unit),
        };
        char::from_u32(scalar).ok_or_else(|| string_error(INVALID_UNICODE, self.offset))
    }
}

#[cold]
#[inline(never)]
fn string_error(message: &str, offset: usize) -> ReadError {
    ReadError::syntax(message, offset)
}

/// A string for messages: JSON-quoted, at most 40 characters.
pub(crate) fn quote(text: &str) -> String {
    let shortened = if text.chars().count() > 40 {
        let mut short: String = text.chars().take(37).collect();
        short.push_str("...");
        Cow::Owned(short)
    } else {
        Cow::Borrowed(text)
    };
    let mut quoted = String::with_capacity(shortened.len() + 2);
    write_quoted(&mut quoted, &shortened);
    quoted
}

pub(crate) fn write_quoted(out: &mut String, text: &str) {
    const HEX: &[u8; 16] = b"0123456789abcdef";

    out.push('"');
    let mut start = 0;
    for (index, byte) in text.bytes().enumerate() {
        let escaped = match byte {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            0x08 => "\\b",
            0x0c => "\\f",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0..=0x1f => {
                out.push_str(&text[start..index]);
                out.push_str("\\u00");
                out.push(char::from(HEX[usize::from(byte >> 4)]));
                out.push(char::from(HEX[usize::from(byte & 0x0f)]));
                start = index + 1;
                continue;
            }
            _ => continue,
        };
        out.push_str(&text[start..index]);
        out.push_str(escaped);
        start = index + 1;
    }
    out.push_str(&text[start..]);
    out.push('"');
}
