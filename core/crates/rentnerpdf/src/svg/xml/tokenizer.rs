//! Borrowed tokens for XML 1.0, with namespace-qualified names and no DTDs.

use super::value::{RawValue, ValueKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Name<'input> {
    pub(super) prefix: Option<&'input str>,
    pub(super) local: &'input str,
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

#[derive(Debug)]
pub(super) struct SyntaxError {
    pub(super) offset: usize,
    pub(super) message: &'static str,
}

enum State {
    Initial,
    Content,
    StartTag,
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

    pub(super) fn next(&mut self) -> Result<Option<SpannedToken<'input>>, SyntaxError> {
        match self.state {
            State::Initial => {
                self.declaration()?;
                self.state = State::Content;
            }
            State::StartTag => return self.start_tag().map(Some),
            State::Content => {}
        }

        let offset = self.offset;
        let remaining = self.remaining();
        if remaining.is_empty() {
            return Ok(None);
        }

        let token = if self.consume("<!--") {
            let comment = self.delimited("-->", "unterminated XML comment")?;
            if comment.contains("--") || comment.ends_with('-') {
                return Err(SyntaxError {
                    offset,
                    message: "invalid XML comment",
                });
            }
            Token::Comment
        } else if self.consume("<![CDATA[") {
            let (value, invalid) = self.scan_value(ValueKind::Cdata, |byte, tail| {
                byte == b']' && tail.starts_with(b"]]>")
            });
            if value.raw.len() == self.remaining().len() {
                return Err(self.error("unterminated CDATA section"));
            }
            check_character(invalid)?;
            self.offset += value.raw.len() + 3;
            Token::Cdata(value)
        } else if self.consume("<?") {
            Token::Pi(self.processing_instruction()?)
        } else if self.consume("</") {
            let name = self.qualified_name()?;
            self.skip_space();
            self.require(">", "expected '>' after XML closing tag")?;
            Token::End(name)
        } else if remaining.starts_with("<!") {
            return Err(self.error("DTD and markup declarations are not supported"));
        } else if self.consume("<") {
            let name = self.qualified_name()?;
            self.state = State::StartTag;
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
                return Err(SyntaxError {
                    offset: offset + position,
                    message: "unexpected ']]>' in XML text",
                });
            }
            self.offset += text.raw.len();
            Token::Text(text)
        };

        Ok(Some(SpannedToken { offset, token }))
    }

    fn start_tag(&mut self) -> Result<SpannedToken<'input>, SyntaxError> {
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
                return Err(self.error("unterminated XML start tag"));
            }
            if !has_space {
                return Err(self.error("expected whitespace before XML attribute"));
            }
            let name = self.qualified_name()?;
            let value = self.quoted_value()?;
            Token::Attribute { name, value }
        };
        Ok(SpannedToken { offset, token })
    }

    fn declaration(&mut self) -> Result<(), SyntaxError> {
        if !self
            .remaining()
            .strip_prefix("<?xml")
            .and_then(|tail| tail.as_bytes().first().copied())
            .is_some_and(is_xml_space)
        {
            return Ok(());
        }

        self.offset += "<?xml".len();
        self.skip_space();
        let version = self.declaration_value("version")?;
        if !version
            .strip_prefix("1.")
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(self.error("invalid XML version"));
        }

        let mut has_space = self.skip_space();
        if has_space && self.remaining().starts_with("encoding") {
            let encoding = self.declaration_value("encoding")?;
            let mut bytes = encoding.bytes();
            if !bytes.next().is_some_and(|b| b.is_ascii_alphabetic())
                || !bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            {
                return Err(self.error("invalid XML encoding name"));
            }
            has_space = self.skip_space();
        }
        if has_space && self.remaining().starts_with("standalone") {
            let standalone = self.declaration_value("standalone")?;
            if !matches!(standalone, "yes" | "no") {
                return Err(self.error("invalid XML standalone value"));
            }
            self.skip_space();
        }
        self.require("?>", "expected '?>' after XML declaration")
    }

    fn declaration_value(&mut self, field: &'static str) -> Result<&'input str, SyntaxError> {
        self.require(field, "expected XML declaration field")?;
        self.quoted_value().map(|value| value.raw)
    }

    fn processing_instruction(&mut self) -> Result<&'input str, SyntaxError> {
        let offset = self.offset;
        let target = self.name_part()?;
        if target.eq_ignore_ascii_case("xml") {
            return Err(SyntaxError {
                offset,
                message: "unexpected XML declaration or reserved PI target",
            });
        }
        if !self.skip_space() && !self.remaining().starts_with("?>") {
            return Err(self.error("expected whitespace or '?>' after XML PI target"));
        }
        self.delimited("?>", "unterminated XML processing instruction")?;
        Ok(target)
    }

    fn qualified_name(&mut self) -> Result<Name<'input>, SyntaxError> {
        let first = self.name_part()?;
        if !self.consume(":") {
            return Ok(Name {
                prefix: None,
                local: first,
            });
        }
        let local = self.name_part()?;
        if self.remaining().starts_with(':') {
            return Err(self.error("multiple colons in XML name"));
        }
        Ok(Name {
            prefix: Some(first),
            local,
        })
    }

    fn name_part(&mut self) -> Result<&'input str, SyntaxError> {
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
            return Err(self.error("invalid XML name"));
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

    fn quoted_value(&mut self) -> Result<RawValue<'input>, SyntaxError> {
        self.skip_space();
        self.require("=", "expected '=' in XML attribute")?;
        self.skip_space();
        let quote = match self.remaining().as_bytes().first() {
            Some(&quote @ (b'\'' | b'"')) => quote,
            _ => return Err(self.error("expected quoted XML value")),
        };
        self.offset += 1;

        let (value, invalid) = self.scan_value(ValueKind::Attribute, |byte, _| {
            byte == quote || byte == b'<'
        });
        let delimiter = self.remaining().as_bytes().get(value.raw.len()).copied();
        let Some(delimiter) = delimiter else {
            return Err(self.error("unterminated quoted XML value"));
        };
        check_character(invalid)?;
        self.offset += value.raw.len();
        if delimiter == b'<' {
            return Err(self.error("unexpected '<' in quoted XML value"));
        }
        self.offset += 1;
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

    fn delimited(
        &mut self,
        delimiter: &str,
        message: &'static str,
    ) -> Result<&'input str, SyntaxError> {
        let remaining = self.remaining();
        let end = remaining
            .find(delimiter)
            .ok_or_else(|| self.error(message))?;
        let value = &remaining[..end];
        validate_characters(value, self.offset)?;
        self.offset += end + delimiter.len();
        Ok(value)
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

    fn require(&mut self, literal: &str, message: &'static str) -> Result<(), SyntaxError> {
        if self.consume(literal) {
            Ok(())
        } else {
            Err(self.error(message))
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

    fn error(&self, message: &'static str) -> SyntaxError {
        SyntaxError {
            offset: self.offset,
            message,
        }
    }
}

pub(super) fn is_xml_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

pub(super) fn is_xml_char(ch: char) -> bool {
    matches!(ch, '\t' | '\r' | '\n')
        || matches!(ch as u32, 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}

fn validate_characters(text: &str, offset: usize) -> Result<(), SyntaxError> {
    check_character(
        text.char_indices()
            .find_map(|(index, ch)| (!is_xml_char(ch)).then_some(offset + index)),
    )
}

fn check_character(invalid: Option<usize>) -> Result<(), SyntaxError> {
    if let Some(offset) = invalid {
        return Err(SyntaxError {
            offset,
            message: "invalid XML character",
        });
    }
    Ok(())
}

fn is_ascii_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

// NameStartChar from XML 1.0 Fifth Edition, excluding ':' in NCNames.
fn is_name_start(ch: char) -> bool {
    ch.is_ascii_alphabetic()
        || ch == '_'
        || matches!(ch as u32,
            0x00C0..=0x00D6 | 0x00D8..=0x00F6 | 0x00F8..=0x02FF
            | 0x0370..=0x037D | 0x037F..=0x1FFF | 0x200C..=0x200D
            | 0x2070..=0x218F | 0x2C00..=0x2FEF | 0x3001..=0xD7FF
            | 0xF900..=0xFDCF | 0xFDF0..=0xFFFD | 0x10000..=0xEFFFF)
}

fn is_name_char(ch: char) -> bool {
    is_name_start(ch)
        || matches!(ch, '0'..='9' | '-' | '.' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}
