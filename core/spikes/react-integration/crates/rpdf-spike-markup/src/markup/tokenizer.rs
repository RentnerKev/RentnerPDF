//! Zero-copy tokenizer for the restricted markup dialect.
//!
//! The dialect is what React's server renderer emits for custom elements:
//! start tags with double-quoted attributes, explicit end tags, text with the
//! five HTML escapes, and comments (`<!-- -->` text separators and Suspense
//! boundary markers). Doctypes, CDATA and raw-text elements are not part of
//! the dialect and are rejected by the parser as unsupported elements.

use memchr::{memchr, memmem};

use crate::error::Error;

/// One markup token; slices borrow from the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Token<'a> {
    /// Raw text (entities not decoded yet).
    Text(&'a str),
    /// Comment body between `<!--` and `-->`.
    Comment(&'a str),
    /// Start tag.
    Start {
        name: &'a str,
        attributes: Attributes<'a>,
        self_closing: bool,
    },
    /// End tag.
    End(&'a str),
}

pub(crate) struct Tokenizer<'a> {
    src: &'a str,
    pos: usize,
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || byte == b':'
}

impl<'a> Tokenizer<'a> {
    pub(crate) fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    /// Returns the next token and its byte offset.
    pub(crate) fn next_token(&mut self) -> Result<Option<(usize, Token<'a>)>, Error> {
        let bytes = self.src.as_bytes();
        let start = self.pos;
        if start >= bytes.len() {
            return Ok(None);
        }
        if bytes[start] != b'<' {
            let end = memchr(b'<', &bytes[start..]).map_or(bytes.len(), |index| start + index);
            self.pos = end;
            return Ok(Some((start, Token::Text(&self.src[start..end]))));
        }
        let rest = &bytes[start..];
        if rest.starts_with(b"<!--") {
            let body = start + 4;
            let Some(length) = memmem::find(&bytes[body..], b"-->") else {
                return Err(Error::invalid("unterminated comment").at_offset(start));
            };
            self.pos = body + length + 3;
            return Ok(Some((
                start,
                Token::Comment(&self.src[body..body + length]),
            )));
        }
        if rest.get(1) == Some(&b'/') {
            let name_end = self.scan_name(start + 2);
            let close = skip_whitespace(bytes, name_end);
            if name_end == start + 2 || bytes.get(close) != Some(&b'>') {
                return Err(Error::invalid("malformed end tag").at_offset(start));
            }
            self.pos = close + 1;
            return Ok(Some((start, Token::End(&self.src[start + 2..name_end]))));
        }
        let name_end = self.scan_name(start + 1);
        if name_end == start + 1 {
            return Err(Error::invalid("unexpected `<`").at_offset(start));
        }
        let (tag_end, self_closing) = find_tag_end(bytes, name_end)
            .ok_or_else(|| Error::invalid("unterminated start tag").at_offset(start))?;
        let attributes_end = if self_closing { tag_end - 1 } else { tag_end };
        self.pos = tag_end + 1;
        Ok(Some((
            start,
            Token::Start {
                name: &self.src[start + 1..name_end],
                attributes: Attributes {
                    raw: &self.src[name_end..attributes_end],
                    offset: name_end,
                },
                self_closing,
            },
        )))
    }

    fn scan_name(&self, from: usize) -> usize {
        let bytes = self.src.as_bytes();
        let mut end = from;
        while end < bytes.len() && is_name_byte(bytes[end]) {
            end += 1;
        }
        end
    }
}

fn skip_whitespace(bytes: &[u8], mut index: usize) -> usize {
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

/// Finds the `>` that closes a start tag, honoring quoted attribute values.
fn find_tag_end(bytes: &[u8], from: usize) -> Option<(usize, bool)> {
    let mut quote: Option<u8> = None;
    for (index, &byte) in bytes.iter().enumerate().skip(from) {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some((index, index > from && bytes[index - 1] == b'/')),
            None => {}
        }
    }
    None
}

/// The raw attribute section of a start tag, parsed lazily.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Attributes<'a> {
    raw: &'a str,
    offset: usize,
}

/// One attribute: name and raw (still escaped) value; `None` for bare names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Attribute<'a> {
    pub(crate) name: &'a str,
    pub(crate) value: Option<&'a str>,
}

impl<'a> IntoIterator for Attributes<'a> {
    type Item = Result<Attribute<'a>, Error>;
    type IntoIter = AttributeIter<'a>;

    fn into_iter(self) -> AttributeIter<'a> {
        AttributeIter {
            raw: self.raw,
            offset: self.offset,
            pos: 0,
        }
    }
}

pub(crate) struct AttributeIter<'a> {
    raw: &'a str,
    offset: usize,
    pos: usize,
}

impl<'a> Iterator for AttributeIter<'a> {
    type Item = Result<Attribute<'a>, Error>;

    fn next(&mut self) -> Option<Self::Item> {
        let bytes = self.raw.as_bytes();
        let start = skip_whitespace(bytes, self.pos);
        if start >= bytes.len() {
            return None;
        }
        let mut end = start;
        while end < bytes.len() && !bytes[end].is_ascii_whitespace() && bytes[end] != b'=' {
            end += 1;
        }
        if end == start {
            self.pos = bytes.len();
            return Some(Err(
                Error::invalid("malformed attribute").at_offset(self.offset + start)
            ));
        }
        let name = &self.raw[start..end];
        if bytes.get(end) != Some(&b'=') {
            self.pos = end;
            return Some(Ok(Attribute { name, value: None }));
        }
        let quote_at = end + 1;
        let Some(&quote) = bytes
            .get(quote_at)
            .filter(|byte| matches!(byte, b'"' | b'\''))
        else {
            self.pos = bytes.len();
            return Some(Err(Error::invalid(format!(
                "attribute `{name}` must use a quoted value"
            ))
            .at_offset(self.offset + start)));
        };
        let value_start = quote_at + 1;
        let Some(length) = memchr(quote, &bytes[value_start..]) else {
            self.pos = bytes.len();
            return Some(Err(Error::invalid(format!(
                "attribute `{name}` has an unterminated value"
            ))
            .at_offset(self.offset + start)));
        };
        self.pos = value_start + length + 1;
        Some(Ok(Attribute {
            name,
            value: Some(&self.raw[value_start..value_start + length]),
        }))
    }
}
