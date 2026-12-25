//! A small PostScript tokenizer with what CMap files need.
//!
//! It reads numbers, literal and executable names, literal, hexadecimal and ASCII base-85
//! strings and procedures, whose bodies it skips. The `[`, `]`, `<<` and `>>` delimiters
//! are returned as executable names, so the CMap parser can read arrays itself. Nothing
//! is executed.

mod number;
mod string;

use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::trivia::{
    is_eol_character, is_regular_character, is_white_space_character,
};
use string::PsString;

/// A PostScript token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Token<'a> {
    /// An integer, including radix numbers such as `16#FF`.
    Integer(i64),
    /// A real number. CMaps only use integers, so its value is not kept.
    Real,
    /// A name.
    Name(Name<'a>),
    /// A string, still encoded.
    String(PsString<'a>),
    /// A procedure (`{...}`). Its body is skipped.
    Procedure,
}

/// A PostScript name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Name<'a> {
    bytes: &'a [u8],
    literal: bool,
}

impl<'a> Name<'a> {
    /// Whether this is a literal name (`/Name`) rather than an executable one (`name`).
    ///
    /// Immediately evaluated names (`//name`) count as executable.
    pub(super) fn is_literal(&self) -> bool {
        self.literal
    }

    /// The bytes of the name, without its slashes.
    pub(super) fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }
}

/// Reads PostScript tokens from a byte string.
///
/// When a token is malformed, the scanner stays where reading it stopped: at the end of the
/// data for an unterminated string or procedure, behind a number that is out of range, and
/// before a stray `)`, `}` or `>`. CMap parsing continues from there when it ignores the
/// error.
pub(super) struct Scanner<'a> {
    reader: Reader<'a>,
}

impl<'a> Scanner<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        Self {
            reader: Reader::new(data),
        }
    }

    /// Skip white space and comments and return whether the data has ended.
    pub(super) fn at_end(&mut self) -> bool {
        skip_white_space_and_comments(&mut self.reader);
        self.reader.at_end()
    }

    /// Read the next token; `None` at the end of the data or for a malformed token.
    pub(super) fn next_token(&mut self) -> Option<Token<'a>> {
        read_token(&mut self.reader)
    }

    /// Read the next token if it is a string.
    pub(super) fn next_string(&mut self) -> Option<PsString<'a>> {
        match self.next_token()? {
            Token::String(string) => Some(string),
            _ => None,
        }
    }

    /// Read the next token if it is an integer.
    pub(super) fn next_integer(&mut self) -> Option<i64> {
        match self.next_token()? {
            Token::Integer(value) => Some(value),
            _ => None,
        }
    }
}

fn read_token<'a>(r: &mut Reader<'a>) -> Option<Token<'a>> {
    skip_white_space_and_comments(r);

    match r.peek_byte()? {
        b'(' => string::read_literal(r).map(|data| Token::String(PsString::Literal(data))),
        b'<' => match r.peek_bytes(2) {
            Some(b"<~") => {
                string::read_ascii85(r).map(|data| Token::String(PsString::Ascii85(data)))
            }
            Some(b"<<") => read_delimiter(r, 2),
            _ => string::read_hex(r).map(|data| Token::String(PsString::Hex(data))),
        },
        b'>' => match r.peek_bytes(2) {
            Some(b">>") => read_delimiter(r, 2),
            _ => None,
        },
        b'[' | b']' => read_delimiter(r, 1),
        b'{' => skip_procedure(r).map(|()| Token::Procedure),
        b'/' => {
            r.forward();
            let literal = r.forward_tag(b"/").is_none();
            let bytes = read_regular(r)?;

            Some(Token::Name(Name { bytes, literal }))
        }
        b'.' | b'+' | b'-' | b'0'..=b'9' => {
            // The first byte is regular, so the token is never empty.
            let bytes = read_regular(r)?;

            match number::parse(bytes) {
                Ok(token) => Some(token),
                // Tokens such as `-`, `1st` or `16#` are names.
                Err(number::Error::NotANumber) => Some(Token::Name(Name {
                    bytes,
                    literal: false,
                })),
                Err(number::Error::LimitCheck) => None,
            }
        }
        _ => {
            let bytes = read_regular(r)?;

            (!bytes.is_empty()).then_some(Token::Name(Name {
                bytes,
                literal: false,
            }))
        }
    }
}

/// Read a delimiter of `len` bytes as an executable name.
fn read_delimiter<'a>(r: &mut Reader<'a>, len: usize) -> Option<Token<'a>> {
    r.read_bytes(len).map(|bytes| {
        Token::Name(Name {
            bytes,
            literal: false,
        })
    })
}

/// Read a run of regular characters, which may be empty.
fn read_regular<'a>(r: &mut Reader<'a>) -> Option<&'a [u8]> {
    let start = r.offset();
    r.forward_while(is_regular_character);

    r.range(start..r.offset())
}

/// Skip a procedure with its nested procedures, strings and comments.
fn skip_procedure(r: &mut Reader<'_>) -> Option<()> {
    r.forward_tag(b"{")?;
    let mut depth = 1_usize;

    while depth > 0 {
        match r.peek_byte()? {
            b'{' => {
                r.forward();
                depth += 1;
            }
            b'}' => {
                r.forward();
                depth -= 1;
            }
            b'(' => {
                string::read_literal(r)?;
            }
            b'<' => match r.peek_bytes(2) {
                Some(b"<~") => {
                    string::read_ascii85(r)?;
                }
                Some(b"<<") => r.forward_tag(b"<<")?,
                _ => {
                    string::read_hex(r)?;
                }
            },
            b'%' => skip_white_space_and_comments(r),
            _ => r.forward(),
        }
    }

    Some(())
}

fn skip_white_space_and_comments(r: &mut Reader<'_>) {
    loop {
        match r.peek_byte() {
            Some(b) if is_white_space_character(b) => r.forward(),
            Some(b'%') => {
                r.forward();
                r.forward_while(|b| !is_eol_character(b));
            }
            _ => return,
        }
    }
}

#[cfg(test)]
mod tests;
