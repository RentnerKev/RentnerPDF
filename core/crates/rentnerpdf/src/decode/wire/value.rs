use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::number::{Number, float_text};
use super::{MAX_CONTAINERS, ReadError, Reader, container_eof, container_separator, write_quoted};

/// Values buffered for late discriminators. The ordered map keeps the
/// normalization used before typed IR conversion, including last-wins keys
/// in nested objects. The outer tagged object checks its own duplicates.
pub(crate) struct BufferedValue<'a>(Value<'a>);

enum Value<'a> {
    Null,
    Boolean(bool),
    Number(Number),
    String(Cow<'a, str>),
    Array(Vec<BufferedValue<'a>>),
    Object(BTreeMap<Cow<'a, str>, BufferedValue<'a>>),
}

enum Frame<'a> {
    Array(Vec<BufferedValue<'a>>),
    Object(BTreeMap<Cow<'a, str>, BufferedValue<'a>>, Cow<'a, str>),
}

impl BufferedValue<'_> {
    pub(crate) fn write_object(fields: &BTreeMap<Cow<'_, str>, Self>, out: &mut String) {
        out.push('{');
        for (index, (key, value)) in fields.iter().enumerate() {
            if index != 0 {
                out.push(',');
            }
            write_quoted(out, key);
            out.push(':');
            value.write(out);
        }
        out.push('}');
    }

    fn write(&self, out: &mut String) {
        match &self.0 {
            Value::Null => out.push_str("null"),
            Value::Boolean(value) => out.push_str(if *value { "true" } else { "false" }),
            Value::Number(Number::Unsigned(value)) => {
                let _ = write!(out, "{value}");
            }
            Value::Number(Number::Signed(value)) => {
                let _ = write!(out, "{value}");
            }
            Value::Number(Number::Float(value)) => out.push_str(&float_text(*value)),
            Value::String(value) => write_quoted(out, value),
            Value::Array(values) => {
                out.push('[');
                for (index, value) in values.iter().enumerate() {
                    if index != 0 {
                        out.push(',');
                    }
                    value.write(out);
                }
                out.push(']');
            }
            Value::Object(fields) => Self::write_object(fields, out),
        }
    }
}

impl<'a> Reader<'a> {
    pub(crate) fn buffered_value(&mut self) -> Result<BufferedValue<'a>, ReadError> {
        let start = self.peek();
        if start.is_none() {
            return Err(self.syntax("EOF while parsing a value"));
        }
        let first = self.first;
        let buffered = self.read_buffered_node();
        self.first = first;
        let (value, excess) = buffered?;
        if !matches!(start, Some(b'"' | b'[' | b'{')) {
            self.end_scalar()?;
        }
        match excess {
            Some(position) => Err(ReadError::recursion_limit(position)),
            None => Ok(value),
        }
    }

    fn read_buffered_node(&mut self) -> Result<(BufferedValue<'a>, Option<usize>), ReadError> {
        let mut frames = Vec::new();
        let limit = usize::from(MAX_CONTAINERS);
        let mut excess = None;
        loop {
            let mut value = BufferedValue(match self.peek() {
                Some(b'n') => {
                    self.literal(b"null")?;
                    Value::Null
                }
                Some(b't' | b'f') => Value::Boolean(self.boolean()?),
                Some(b'-' | b'0'..=b'9') => Value::Number(self.number()?),
                Some(b'"') => Value::String(self.string()?),
                Some(open @ (b'[' | b'{')) => {
                    let position = self.position();
                    if frames.len() == limit {
                        return Err(ReadError::recursion_limit(position));
                    }
                    // Report syntax errors within the buffered token before
                    // applying the limit shared with the enclosing IR.
                    if frames.len() + usize::from(self.depth) == limit {
                        excess.get_or_insert(position);
                    }
                    self.offset = position + 1;
                    self.first = true;
                    if open == b'[' {
                        if self.next_member(b']')? {
                            frames.push(Frame::Array(Vec::new()));
                            continue;
                        }
                        self.offset = self.position() + 1;
                        Value::Array(Vec::new())
                    } else {
                        if self.next_member(b'}')? {
                            frames.push(Frame::Object(BTreeMap::new(), self.buffered_key()?));
                            continue;
                        }
                        self.offset = self.position() + 1;
                        Value::Object(BTreeMap::new())
                    }
                }
                Some(_) => return Err(self.syntax_here("expected value")),
                None => return Err(self.syntax_here("EOF while parsing a value")),
            });

            loop {
                let Some(frame) = frames.pop() else {
                    return Ok((value, excess));
                };
                self.first = false;
                value = BufferedValue(match frame {
                    Frame::Array(mut values) => {
                        values.push(value);
                        if self.next_member(b']')? {
                            frames.push(Frame::Array(values));
                            break;
                        }
                        Value::Array(values)
                    }
                    Frame::Object(mut fields, key) => {
                        fields.insert(key, value);
                        if self.next_member(b'}')? {
                            frames.push(Frame::Object(fields, self.buffered_key()?));
                            break;
                        }
                        Value::Object(fields)
                    }
                });
                self.offset = self.position() + 1;
            }
        }
    }

    fn buffered_key(&mut self) -> Result<Cow<'a, str>, ReadError> {
        let key = self.key()?;
        self.colon()?;
        Ok(key)
    }

    pub(crate) fn skip(&mut self) -> Result<(), ReadError> {
        self.skip_value::<false>()
    }

    /// Validate the buffered grammar without constructing a value tree. On
    /// failure the original reader supplies the buffered diagnostic positions.
    pub(crate) fn skip_buffered(&mut self) -> Result<(), ReadError> {
        let mut probe = *self;
        if probe.skip_value::<true>().is_ok() {
            self.offset = probe.offset;
            Ok(())
        } else {
            self.buffered_value().map(drop)
        }
    }

    fn skip_value<const CHECKED: bool>(&mut self) -> Result<(), ReadError> {
        let start = self.peek();
        self.raw_value::<CHECKED>()?;
        if matches!(start, Some(b'"' | b'[' | b'{')) {
            Ok(())
        } else {
            self.end_scalar()
        }
    }

    pub(super) fn raw_value<const CHECKED: bool>(&mut self) -> Result<(), ReadError> {
        self.skip_ws();
        let start = self.offset;
        self.scan_raw_value::<CHECKED>()?;
        if self.utf8.is_none()
            && let Err(error) = std::str::from_utf8(&self.input[start..self.offset])
        {
            return Err(ReadError::new(
                "invalid unicode code point".into(),
                start + error.valid_up_to() + 1,
                true,
            ));
        }
        Ok(())
    }

    /// Version negotiation skips values of an unknown schema. It validates
    /// their syntax without allocating values or recursing on the Rust stack.
    fn scan_raw_value<const CHECKED: bool>(&mut self) -> Result<(), ReadError> {
        let mut containers = Vec::new();
        let mut bounded = [0; MAX_CONTAINERS as usize];
        let mut depth = 0;
        loop {
            match self.peek() {
                Some(b'n') => self.literal(b"null")?,
                Some(b't') => self.literal(b"true")?,
                Some(b'f') => self.literal(b"false")?,
                Some(b'-' | b'0'..=b'9') if CHECKED => {
                    self.number()?;
                }
                Some(b'-' | b'0'..=b'9') => self.skip_number()?,
                Some(b'"') => self.skip_string::<CHECKED>()?,
                Some(open @ (b'[' | b'{')) => {
                    if CHECKED && depth + usize::from(self.depth) >= bounded.len() {
                        return Err(ReadError::recursion_limit(self.offset));
                    }
                    self.offset += 1;
                    let close = if open == b'[' { b']' } else { b'}' };
                    match self.peek() {
                        Some(byte) if byte == close => self.offset += 1,
                        Some(_) => {
                            if CHECKED {
                                bounded[depth] = close;
                                depth += 1;
                            } else {
                                containers.push(close);
                            }
                            if close == b'}' {
                                self.raw_key::<CHECKED>()?;
                            }
                            continue;
                        }
                        None => return Err(self.syntax_here(container_eof(close))),
                    }
                }
                Some(_) => return Err(self.syntax_here("expected value")),
                None => return Err(self.syntax_here("EOF while parsing a value")),
            }

            loop {
                let close = if CHECKED {
                    depth.checked_sub(1).map(|index| bounded[index])
                } else {
                    containers.last().copied()
                };
                let Some(close) = close else {
                    return Ok(());
                };
                match self.peek() {
                    Some(byte) if byte == close => {
                        self.offset += 1;
                        if CHECKED {
                            depth -= 1;
                        } else {
                            containers.pop();
                        }
                    }
                    Some(b',') => {
                        self.offset += 1;
                        if close == b'}' {
                            self.raw_key::<CHECKED>()?;
                        }
                        break;
                    }
                    Some(_) => return Err(self.syntax_here(container_separator(close))),
                    None => return Err(self.syntax_here(container_eof(close))),
                }
            }
        }
    }

    fn raw_key<const CHECKED: bool>(&mut self) -> Result<(), ReadError> {
        match self.peek() {
            Some(b'"') => self.skip_string::<CHECKED>()?,
            Some(_) => return Err(self.syntax_here("key must be a string")),
            None => return Err(self.syntax_here(container_eof(b'}'))),
        }
        self.colon()
    }
}
