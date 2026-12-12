//! Splits markup into start tags, end tags and raw text, skipping comments.
//!
//! The lexer borrows everything from the input: names, attribute values and
//! text are slices whose character references are decoded only when a
//! value is used ([`super::values`]).

use crate::error::{Error, ErrorCode};

/// The most attributes one element may have; the vocabulary uses at most 16.
const MAX_ATTRIBUTES: usize = 32;

/// A piece of markup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Token<'a> {
    /// `<name …>`; the attributes are in [`Lexer::attributes`] until the
    /// next token is read.
    Start(&'a str),
    /// `</name>`.
    End(&'a str),
    /// Raw text up to the next tag, with character references undecoded.
    Text(&'a str),
}

/// Reads tokens from markup that is already valid UTF-8.
pub(super) struct Lexer<'a> {
    source: &'a str,
    at: usize,
    attributes: Vec<(&'a str, &'a str)>,
}

impl<'a> Lexer<'a> {
    pub(super) fn new(source: &'a str) -> Self {
        Self {
            source,
            at: 0,
            attributes: Vec::new(),
        }
    }

    /// The attributes of the last [`Token::Start`] as name and raw value.
    pub(super) fn attributes(&self) -> &[(&'a str, &'a str)] {
        &self.attributes
    }

    /// The next token, or `None` at the end of the input.
    ///
    /// # Errors
    ///
    /// `INCOMPLETE_RENDER` for React's markers of failed or pending Suspense
    /// boundaries (`<!--$!-->`, `<!--$?-->`), `INVALID_DOCUMENT` for
    /// anything that is not a tag, a comment or text of the dialect, and
    /// `LIMIT_EXCEEDED` for elements with too many attributes.
    pub(super) fn next_token(&mut self) -> Result<Option<Token<'a>>, Error> {
        loop {
            let rest = self.source.get(self.at..).unwrap_or_default();
            if rest.is_empty() {
                return Ok(None);
            }
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                self.at += end;
                return Ok(Some(Token::Text(rest.get(..end).unwrap_or_default())));
            }
            if let Some(comment) = rest.strip_prefix("<!--") {
                self.comment(comment)?;
                continue;
            }
            if let Some(after) = rest.strip_prefix("</") {
                return self.end_tag(after).map(Some);
            }
            return self.start_tag(rest).map(Some);
        }
    }

    /// Skips a comment; React's boundary markers of an incomplete render
    /// are errors, every other comment is ignored.
    fn comment(&mut self, comment: &'a str) -> Result<(), Error> {
        let Some(end) = comment.find("-->") else {
            return Err(self.invalid("a comment is not closed with `-->`"));
        };
        let content = comment.get(..end).unwrap_or_default();
        if content.starts_with("$!") || content.starts_with("$?") {
            return Err(incomplete(content));
        }
        self.at += "<!--".len() + end + "-->".len();
        Ok(())
    }

    fn end_tag(&mut self, after: &'a str) -> Result<Token<'a>, Error> {
        let length = name_length(after);
        let name = after.get(..length).unwrap_or_default();
        if name.is_empty()
            || !after
                .get(length..)
                .is_some_and(|rest| rest.starts_with('>'))
        {
            return Err(self.invalid("an end tag must be `</name>`"));
        }
        self.at += "</".len() + length + ">".len();
        Ok(Token::End(name))
    }

    fn start_tag(&mut self, rest: &'a str) -> Result<Token<'a>, Error> {
        let after = rest.get(1..).unwrap_or_default();
        let length = name_length(after);
        let name = after.get(..length).unwrap_or_default();
        if name.is_empty() {
            return Err(
                self.invalid("`<` must start an element of the dialect; text writes it as `&lt;`")
            );
        }
        self.attributes.clear();
        let bytes = after.as_bytes();
        let mut at = length;
        loop {
            let spaces = after
                .get(at..)
                .unwrap_or_default()
                .bytes()
                .take_while(u8::is_ascii_whitespace)
                .count();
            at += spaces;
            match bytes.get(at) {
                Some(b'>') => break,
                Some(b'/') => {
                    return Err(self.invalid(format!(
                        "<{name}/> is self-closing; elements need an end tag `</{name}>`"
                    )));
                }
                Some(_) if spaces == 0 => {
                    return Err(self.invalid(format!(
                        "attributes of <{name}> must be separated by white space"
                    )));
                }
                Some(_) => {}
                None => return Err(self.invalid(format!("the start tag <{name}> is not closed"))),
            }
            let attribute = after.get(at..).unwrap_or_default();
            let name_end = attribute
                .bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric() || b"-_.:".contains(byte))
                .count();
            let attribute_name = attribute.get(..name_end).unwrap_or_default();
            let Some(value) = attribute
                .get(name_end..)
                .and_then(|rest| rest.strip_prefix("=\""))
            else {
                return Err(self.invalid(format!(
                    "attributes of <{name}> must be written `name=\"value\"`"
                )));
            };
            let Some(value_end) = value.find('"') else {
                return Err(self.invalid(format!("an attribute value of <{name}> is not closed")));
            };
            if self.attributes.len() == MAX_ATTRIBUTES {
                return Err(Error::new(
                    ErrorCode::LimitExceeded,
                    format!("<{name}> has more than {MAX_ATTRIBUTES} attributes"),
                ));
            }
            self.attributes
                .push((attribute_name, value.get(..value_end).unwrap_or_default()));
            at += name_end + "=\"".len() + value_end + "\"".len();
        }
        self.at += 1 + at + 1;
        Ok(Token::Start(name))
    }

    fn invalid(&self, message: impl Into<String>) -> Error {
        Error::new(
            ErrorCode::InvalidDocument,
            format!("{} (markup byte {})", message.into(), self.at),
        )
    }
}

/// Element names are lowercase letters, digits and hyphens.
fn name_length(text: &str) -> usize {
    text.bytes()
        .take_while(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
        .count()
}

fn incomplete(marker: &str) -> Error {
    let (state, marker) = if marker.starts_with("$!") {
        ("a Suspense boundary failed or the render was aborted", "$!")
    } else {
        (
            "a Suspense boundary was still pending when the render ended",
            "$?",
        )
    };
    Error::new(
        ErrorCode::IncompleteRender,
        format!("the React render is incomplete: {state} (<!--{marker}-->)"),
    )
}
