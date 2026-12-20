//! Borrowed tokens for XML 1.0, with namespace-qualified names and no DTDs.

use std::ops::Range;

use super::error::{Error, ErrorKind, Syntax};
use super::source_range;
use super::value::{RawValue, ValueKind};
use crate::xml_name::{is_name_char, is_name_start};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Name<'input> {
    pub(super) prefix: Option<&'input str>,
    pub(super) local: &'input str,
}

impl Name<'_> {
    /// The qualified name as written, as a range of `source`.
    pub(super) fn qualified(self, source: &str) -> Range<usize> {
        let start = source_range(source, self.prefix.unwrap_or(self.local));
        let end = source_range(source, self.local);
        match (start, end) {
            (Some(start), Some(end)) => start.start..end.end,
            _ => 0..0,
        }
    }
}

#[derive(Debug)]
pub(super) enum Token<'input> {
    Start(Name<'input>),
    Attribute {
        name: Name<'input>,
        value: RawValue<'input>,
    },
    OpenEnd {
        empty: bool,
    },
    End(Name<'input>),
    Text(RawValue<'input>),
    Cdata(RawValue<'input>),
    Comment,
    Pi(&'input str),
}

#[derive(Debug)]
pub(super) struct SpannedToken<'input> {
    pub(super) offset: usize,
    pub(super) token: Token<'input>,
}

enum State {
    Initial,
    Content,
    /// Inside the start tag whose qualified name has this range.
    StartTag(Range<usize>),
}

pub(super) struct Tokenizer<'input> {
    input: &'input str,
    offset: usize,
    state: State,
}

impl<'input> Tokenizer<'input> {
    pub(super) fn new(input: &'input str) -> Self {
        Self {
            input,
            offset: if input.starts_with('\u{FEFF}') { 3 } else { 0 },
            state: State::Initial,
        }
    }

    pub(super) fn next(&mut self) -> Result<Option<SpannedToken<'input>>, Error> {
        match &self.state {
            State::Initial => {
                self.declaration()?;
                self.state = State::Content;
            }
            State::StartTag(name) => {
                let name = name.clone();
                return self.start_tag(name).map(Some);
            }
            State::Content => {}
        }

        let offset = self.offset;
        let remaining = self.remaining();
        if remaining.is_empty() {
            return Ok(None);
        }

        let token = if self.consume("<!--") {
            self.comment()?;
            Token::Comment
        } else if self.consume("<![CDATA[") {
            let (value, invalid) = self.scan_value(ValueKind::Cdata, |byte, tail| {
                byte == b']' && tail.starts_with(b"]]>")
            });
            if value.raw.len() == self.remaining().len() {
                return Err(Error::syntax(self.input.len(), Syntax::UnclosedCdata));
            }
            check_character(invalid)?;
            self.offset += value.raw.len() + 3;
            Token::Cdata(value)
        } else if remaining.starts_with("<?") {
            Token::Pi(self.processing_instruction()?)
        } else if self.consume("</") {
            let name = self.qualified_name()?;
            self.skip_space();
            if !self.consume(">") {
                return Err(self.error(Syntax::ExpectedEndTagClose(name.qualified(self.input))));
            }
            Token::End(name)
        } else if remaining.starts_with("<!DOCTYPE") {
            return Err(Error {
                kind: ErrorKind::Doctype,
                offset,
            });
        } else if remaining.starts_with("<!") {
            return Err(self.error(Syntax::MarkupDeclaration));
        } else if self.consume("<") {
            let name = self.qualified_name()?;
            self.state = State::StartTag(name.qualified(self.input));
            Token::Start(name)
        } else {
            let mut cdata_end = None;
            let (text, invalid) = self.scan_value(ValueKind::Text, |byte, tail| {
                if byte == b']' && tail.starts_with(b"]]>") {
                    cdata_end.get_or_insert(remaining.len() - tail.len());
                }
                byte == b'<'
            });
            check_character(invalid)?;
            if let Some(position) = cdata_end {
                return Err(Error::syntax(offset + position, Syntax::CdataEndInText));
            }
            self.offset += text.raw.len();
            Token::Text(text)
        };

        Ok(Some(SpannedToken { offset, token }))
    }

    fn start_tag(&mut self, name: Range<usize>) -> Result<SpannedToken<'input>, Error> {
        let has_space = self.skip_space();
        let offset = self.offset;
        let token = if self.consume("/>") {
            self.state = State::Content;
            Token::OpenEnd { empty: true }
        } else if self.consume(">") {
            self.state = State::Content;
            Token::OpenEnd { empty: false }
        } else {
            if self.remaining().is_empty() {
                return Err(self.error(Syntax::UnclosedStartTag(name)));
            }
            if !has_space {
                return Err(self.error(Syntax::ExpectedSpaceBeforeAttribute));
            }
            let name = self.qualified_name()?;
            let value = self.quoted_value(name.qualified(self.input))?;
            Token::Attribute { name, value }
        };
        Ok(SpannedToken { offset, token })
    }

    /// The comment after `<!--`, which ends at its first `--`.
    fn comment(&mut self) -> Result<(), Error> {
        let remaining = self.remaining();
        let end = remaining
            .find("--")
            .ok_or_else(|| Error::syntax(self.input.len(), Syntax::UnclosedComment))?;
        if remaining.as_bytes().get(end + 2) != Some(&b'>') {
            return Err(Error::syntax(
                self.offset + end,
                Syntax::DoubleHyphenInComment,
            ));
        }
        validate_characters(&remaining[..end], self.offset)?;
        self.offset += end + 3;
        Ok(())
    }

    /// The XML declaration, which only the start of the document may have.
    fn declaration(&mut self) -> Result<(), Error> {
        let start = self.offset;
        if !self
            .remaining()
            .strip_prefix("<?xml")
            .and_then(|tail| tail.as_bytes().first().copied())
            .is_some_and(|byte| byte == b'?' || is_xml_space(byte))
        {
            return Ok(());
        }
        self.offset += "<?xml".len();
        self.declaration_fields()
            .map_err(|_| Error::syntax(start, Syntax::InvalidDeclaration))
    }

    fn declaration_fields(&mut self) -> Result<(), Error> {
        let invalid = || Error::syntax(0, Syntax::InvalidDeclaration);
        if !self.skip_space() {
            return Err(invalid());
        }
        let version = self.declaration_value("version")?;
        if !version
            .strip_prefix("1.")
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(invalid());
        }

        let mut has_space = self.skip_space();
        if has_space && self.remaining().starts_with("encoding") {
            let encoding = self.declaration_value("encoding")?;
            let mut bytes = encoding.bytes();
            if !bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
                || !bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            {
                return Err(invalid());
            }
            has_space = self.skip_space();
        }
        if has_space && self.remaining().starts_with("standalone") {
            let standalone = self.declaration_value("standalone")?;
            if !matches!(standalone, "yes" | "no") {
                return Err(invalid());
            }
            self.skip_space();
        }
        if self.consume("?>") {
            Ok(())
        } else {
            Err(invalid())
        }
    }

    fn declaration_value(&mut self, field: &'static str) -> Result<&'input str, Error> {
        if !self.consume(field) {
            return Err(Error::syntax(0, Syntax::InvalidDeclaration));
        }
        self.quoted_value(0..0).map(|value| value.raw)
    }

    /// A processing instruction from its `<?`; returns its target.
    fn processing_instruction(&mut self) -> Result<&'input str, Error> {
        let start = self.offset;
        self.offset += "<?".len();
        let target = self.name_part()?;
        if target.eq_ignore_ascii_case("xml") {
            return Err(Error::syntax(start, Syntax::LateDeclaration));
        }
        let remaining = self.remaining();
        let end = remaining.find("?>").ok_or_else(|| {
            Error::syntax(self.input.len(), Syntax::UnclosedProcessingInstruction)
        })?;
        if end > 0 && !remaining.starts_with(|c: char| c.is_ascii() && is_xml_space(c as u8)) {
            return Err(self.error(Syntax::ExpectedSpaceAfterTarget));
        }
        validate_characters(&remaining[..end], self.offset)?;
        self.offset += end + 2;
        Ok(target)
    }

    fn qualified_name(&mut self) -> Result<Name<'input>, Error> {
        let first = self.name_part()?;
        if !self.consume(":") {
            return Ok(Name {
                prefix: None,
                local: first,
            });
        }
        let local = self.name_part()?;
        if self.remaining().starts_with(':') {
            return Err(self.error(Syntax::MultipleColons));
        }
        Ok(Name {
            prefix: Some(first),
            local,
        })
    }

    fn name_part(&mut self) -> Result<&'input str, Error> {
        let remaining = self.remaining();
        let bytes = remaining.as_bytes();
        let first = match bytes.first().copied() {
            Some(byte) if is_ascii_name_start(byte) => Some(1),
            Some(byte) if !byte.is_ascii() => remaining
                .chars()
                .next()
                .filter(|&ch| is_name_start(ch))
                .map(char::len_utf8),
            _ => None,
        };
        let Some(first) = first else {
            return Err(self.error(Syntax::ExpectedName));
        };
        let ascii_end = first
            + bytes[first..]
                .iter()
                .take_while(|&&byte| {
                    is_ascii_name_start(byte)
                        || byte.is_ascii_digit()
                        || matches!(byte, b'-' | b'.')
                })
                .count();
        let end = if bytes.get(ascii_end).is_some_and(|byte| !byte.is_ascii()) {
            let tail = &remaining[ascii_end..];
            ascii_end
                + tail
                    .char_indices()
                    .find_map(|(index, ch)| (!is_name_char(ch)).then_some(index))
                    .unwrap_or(tail.len())
        } else {
            ascii_end
        };
        self.offset += end;
        Ok(&remaining[..end])
    }

    /// `= "value"` after the attribute whose qualified name has `name`.
    fn quoted_value(&mut self, name: Range<usize>) -> Result<RawValue<'input>, Error> {
        self.skip_space();
        if !self.consume("=") {
            return Err(self.error(Syntax::ExpectedEquals(name)));
        }
        self.skip_space();
        let quote = match self.remaining().as_bytes().first() {
            Some(&quote @ (b'\'' | b'"')) => quote,
            _ => return Err(self.error(Syntax::ExpectedQuotedValue(name))),
        };
        self.offset += 1;

        let (value, invalid) = self.scan_value(ValueKind::Attribute, |byte, _| byte == quote);
        if value.raw.len() == self.remaining().len() {
            return Err(Error::syntax(self.input.len(), Syntax::UnclosedValue(name)));
        }
        check_character(invalid)?;
        if let Some(less) = value.raw.find('<') {
            return Err(Error::syntax(self.offset + less, Syntax::LessThanInValue));
        }
        self.offset += value.raw.len() + 1;
        Ok(value)
    }

    fn scan_value(
        &self,
        kind: ValueKind,
        mut end: impl FnMut(u8, &[u8]) -> bool,
    ) -> (RawValue<'input>, Option<usize>) {
        let remaining = self.remaining();
        let bytes = remaining.as_bytes();
        let mut index = 0;
        let mut first_normalization = None;
        let mut invalid = None;
        while let Some(&byte) = bytes.get(index) {
            if end(byte, &bytes[index..]) {
                break;
            }
            if byte.is_ascii() {
                if kind.normalizes(byte) {
                    first_normalization.get_or_insert(index);
                }
                if byte < b' ' && !is_xml_space(byte) {
                    invalid.get_or_insert(self.offset + index);
                }
                index += 1;
            } else if let Some(ch) = remaining[index..].chars().next() {
                if !is_xml_char(ch) {
                    invalid.get_or_insert(self.offset + index);
                }
                index += ch.len_utf8();
            }
        }
        (
            RawValue {
                raw: &remaining[..index],
                offset: self.offset,
                first_normalization,
            },
            invalid,
        )
    }

    fn remaining(&self) -> &'input str {
        &self.input[self.offset..]
    }

    fn consume(&mut self, literal: &str) -> bool {
        if self.remaining().starts_with(literal) {
            self.offset += literal.len();
            true
        } else {
            false
        }
    }

    fn skip_space(&mut self) -> bool {
        let length = self
            .remaining()
            .bytes()
            .take_while(|&byte| is_xml_space(byte))
            .count();
        self.offset += length;
        length != 0
    }

    fn error(&self, syntax: Syntax) -> Error {
        Error::syntax(self.offset, syntax)
    }
}

pub(super) fn is_xml_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

pub(super) fn is_xml_char(ch: char) -> bool {
    matches!(ch, '\t' | '\r' | '\n')
        || matches!(ch as u32, 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}

/// The offset of the first character that XML does not allow in `text`,
/// which starts at `offset`.
pub(super) fn invalid_character(text: &str, offset: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte.is_ascii() {
            if byte < b' ' && !is_xml_space(byte) {
                return Some(offset + index);
            }
            index += 1;
        } else {
            let ch = text[index..].chars().next()?;
            if !is_xml_char(ch) {
                return Some(offset + index);
            }
            index += ch.len_utf8();
        }
    }
    None
}

fn validate_characters(text: &str, offset: usize) -> Result<(), Error> {
    check_character(invalid_character(text, offset))
}

fn check_character(invalid: Option<usize>) -> Result<(), Error> {
    match invalid {
        Some(offset) => Err(Error::syntax(offset, Syntax::InvalidCharacter)),
        None => Ok(()),
    }
}

fn is_ascii_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}
