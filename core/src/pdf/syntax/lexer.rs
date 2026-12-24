//! Bounded PDF syntax scans used by both the object reader and its budget: how far a reader advances
//! from a position, and the few values the work model looks at.
//!
//! Extents are upper bounds of what the interpreter examines. Tokens follow its
//! rules exactly (white space, comments, literal strings with escapes, hex
//! strings, names), and a scan stops only where the interpreter must have
//! stopped too: at the end of the object, at the end of the data, at
//! delimiters no object can start with (`)`, `{`, `}`, a lone `>`, a
//! closing bracket of the wrong kind). Where the interpreter is stricter (keys that
//! are not names, malformed numbers or keywords), it fails earlier, so the
//! extent is never too small.
//!
//! Every scan takes an `end` up to which it may read: the budget left. A
//! scan that would read beyond it fails with [`Exceeded`], so no input makes
//! the scans themselves expensive. All loops are iterative.

use std::borrow::Cow;

use crate::number::parse_decimal;

use super::IMPORT_MAX_NESTING;

use super::decode::Refusal;
use super::meter::{Exceeded, Meter};

#[inline(always)]
pub(super) fn is_white(byte: u8) -> bool {
    matches!(byte, 0x00 | 0x09 | 0x0A | 0x0C | 0x0D | 0x20)
}

/// Repair and its work model attempt one indirect-object header per digit run.
pub(super) fn starts_object_number(data: &[u8], position: usize) -> bool {
    data.get(position).is_some_and(u8::is_ascii_digit)
        && (position == 0 || !data.get(position - 1).is_some_and(u8::is_ascii_digit))
}

/// The first position at or after `from` that starts a dictionary (`<<`) or
/// an object number, or the data length. Equivalent to testing each position
/// with [`starts_object_number`] and a `<<` probe, in one pass over the bytes.
pub(super) fn next_scan_stop(data: &[u8], from: usize) -> usize {
    let Some(rest) = data.get(from..) else {
        return data.len();
    };
    let mut previous_digit = from > 0 && data[from - 1].is_ascii_digit();
    for (offset, &byte) in rest.iter().enumerate() {
        let digit = byte.is_ascii_digit();
        if (digit && !previous_digit) || (byte == b'<' && rest.get(offset + 1) == Some(&b'<')) {
            return from + offset;
        }
        previous_digit = digit;
    }
    data.len()
}

#[inline(always)]
fn is_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

#[inline(always)]
pub(super) fn is_regular(byte: u8) -> bool {
    !is_white(byte) && !is_delimiter(byte)
}

/// How a scan ended: after a complete object, or where reading stopped
/// without one (malformed input or the end of the data).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    Done(usize),
    Failed(usize),
}

impl Outcome {
    /// The position the scan reached.
    pub(super) fn position(self) -> usize {
        match self {
            Self::Done(position) | Self::Failed(position) => position,
        }
    }
}

/// The data a scan reads and how far it may read.
#[derive(Clone, Copy)]
pub(super) struct Span<'a> {
    pub(super) data: &'a [u8],
    /// Exclusive bound from the budget, at most `data.len()`.
    pub(super) end: usize,
}

impl<'a> Span<'a> {
    pub(super) fn new(data: &'a [u8], start: usize, budget: u64) -> Self {
        let end = usize::try_from(budget)
            .map_or(data.len(), |budget| start.saturating_add(budget))
            .min(data.len());
        Self { data, end }
    }

    /// The byte at `position`; `Ok(None)` at the end of the data and
    /// [`Exceeded`] at the budget's bound before it.
    ///
    /// The viewer opens a PDF with code that its browser has not optimized
    /// yet, and builds this reader for its size. Calls of the small functions
    /// then cost more than their work, so they are always inlined.
    #[inline(always)]
    fn byte(self, position: usize) -> Result<Option<u8>, Exceeded> {
        if position < self.end {
            Ok(self.data.get(position).copied())
        } else if self.end < self.data.len() {
            Err(Exceeded)
        } else {
            Ok(None)
        }
    }

    pub(super) fn starts_with(self, position: usize, tag: &[u8]) -> bool {
        self.data
            .get(position..)
            .is_some_and(|rest| rest.starts_with(tag))
    }

    pub(super) fn stream_start(self, position: usize) -> Option<usize> {
        if !self.starts_with(position, b"stream") {
            return None;
        }
        let position = position + b"stream".len();
        if self.starts_with(position, b"\r\n") {
            Some(position + 2)
        } else if self.starts_with(position, b"\n") || self.starts_with(position, b"\r") {
            Some(position + 1)
        } else {
            None
        }
    }

    /// The position after white space and comments.
    pub(super) fn trivia(self, mut position: usize) -> Result<usize, Exceeded> {
        while let Some(byte) = self.byte(position)? {
            if is_white(byte) {
                position += 1;
            } else if byte == b'%' {
                position += 1;
                while let Some(byte) = self.byte(position)? {
                    if byte == b'\n' || byte == b'\r' {
                        break;
                    }
                    position += 1;
                }
            } else {
                break;
            }
        }
        Ok(position)
    }

    pub(super) fn whitespace(self, mut position: usize) -> Result<usize, Exceeded> {
        while self.byte(position)?.is_some_and(is_white) {
            position += 1;
        }
        Ok(position)
    }

    /// The position after a run of regular characters.
    fn regular(self, mut position: usize) -> Result<usize, Exceeded> {
        while let Some(byte) = self.byte(position)? {
            if !is_regular(byte) {
                break;
            }
            position += 1;
        }
        Ok(position)
    }

    /// How far the interpreter reads the object at `start` (no trivia before
    /// it): the end of a complete object or where reading fails.
    pub(super) fn object(self, start: usize) -> Result<Outcome, Refusal> {
        self.object_work(start).map(|(outcome, _)| outcome)
    }

    /// Also records the highest nesting level for subsequent reparsing by
    /// the page importer, which reads the nested containers again while copying them.
    pub(super) fn object_work(self, start: usize) -> Result<(Outcome, u64), Refusal> {
        self.object_extent(start, false, |at| Ok(self.regular(at)?))
    }

    /// Checks the exact bytes of a parsed container before reading its raw
    /// children. The caller supplies dictionaries and array bodies, never stream data.
    pub(super) fn reject_direct_streams(self) -> Result<(), Refusal> {
        let mut position = self.trivia(0)?;
        while position < self.end {
            let (Outcome::Done(end), _) =
                self.object_extent(position, true, |at| Ok(self.regular(at)?))?
            else {
                return Err(Refusal::Structure("invalid value in copied PDF objects"));
            };
            position = self.trivia(end)?;
        }
        Ok(())
    }

    pub(super) fn object_extent(
        self,
        start: usize,
        check_streams: bool,
        number_end: impl Fn(usize) -> Result<usize, Refusal>,
    ) -> Result<(Outcome, u64), Refusal> {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Open {
            Dict,
            Array,
        }
        let mut open = [Open::Dict; IMPORT_MAX_NESTING];
        let mut open_len = 0;
        let mut depth = 1_u64;
        let mut position = start;
        loop {
            if open_len > 0 {
                position = self.trivia(position)?;
            }
            let Some(byte) = self.byte(position)? else {
                return Ok((Outcome::Failed(position), depth));
            };
            let next = self.byte(position + 1)?;
            match byte {
                b'<' if next == Some(b'<') => {
                    if open_len >= IMPORT_MAX_NESTING {
                        return Err(Refusal::Structure("more than 128 levels of object nesting"));
                    }
                    open[open_len] = Open::Dict;
                    open_len += 1;
                    depth = depth.max(open_len as u64);
                    position += 2;
                    continue;
                }
                b'>' if next == Some(b'>') && open_len > 0 && open[open_len - 1] == Open::Dict => {
                    open_len -= 1;
                    position += 2;
                    if check_streams && self.stream_start(self.trivia(position)?).is_some() {
                        return Err(Refusal::DirectStream);
                    }
                }
                b'[' => {
                    if open_len >= IMPORT_MAX_NESTING {
                        return Err(Refusal::Structure("more than 128 levels of object nesting"));
                    }
                    open[open_len] = Open::Array;
                    open_len += 1;
                    depth = depth.max(open_len as u64);
                    position += 1;
                    continue;
                }
                b']' if open_len > 0 && open[open_len - 1] == Open::Array => {
                    open_len -= 1;
                    position += 1;
                }
                b'<' => match self.hex_string(position)? {
                    Outcome::Done(after) => position = after,
                    failed @ Outcome::Failed(_) => return Ok((failed, depth)),
                },
                b'(' => match self.literal_string(position)? {
                    Outcome::Done(after) => position = after,
                    failed @ Outcome::Failed(_) => return Ok((failed, depth)),
                },
                b'/' => position = self.regular(position + 1)?,
                // No object starts with these; the interpreter's name-like
                // fallback needs at least one regular character.
                b')' | b'{' | b'}' | b'>' | b']' | b'%' => {
                    return Ok((Outcome::Failed(position), depth));
                }
                _ if is_white(byte) => return Ok((Outcome::Failed(position), depth)),
                b'+' | b'-' | b'.' | b'0'..=b'9' => position = number_end(position)?,
                // `true`, `false`, `null`, `R` and operators.
                _ => position = self.regular(position)?,
            }
            if open_len == 0 {
                return Ok((Outcome::Done(position), depth));
            }
        }
    }

    fn hex_string(self, start: usize) -> Result<Outcome, Exceeded> {
        let mut position = start + 1;
        while let Some(byte) = self.byte(position)? {
            if byte == b'>' {
                return Ok(Outcome::Done(position + 1));
            }
            if !byte.is_ascii_hexdigit() && !is_white(byte) {
                return Ok(Outcome::Failed(position));
            }
            position += 1;
        }
        Ok(Outcome::Failed(position))
    }

    fn literal_string(self, start: usize) -> Result<Outcome, Exceeded> {
        let mut position = start + 1;
        let mut depth = 1_usize;
        while let Some(byte) = self.byte(position)? {
            position += 1;
            match byte {
                b'\\' => {
                    if self.byte(position)?.is_none() {
                        return Ok(Outcome::Failed(position));
                    }
                    position += 1;
                }
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(Outcome::Done(position));
                    }
                }
                _ => {}
            }
        }
        Ok(Outcome::Failed(position))
    }

    /// A reference `num gen R` at `start`: the object number and the
    /// position after it.
    pub(super) fn reference(self, start: usize) -> Result<Option<(u32, usize)>, Exceeded> {
        let Some((number, after)) = self.signed(start)? else {
            return Ok(None);
        };
        let position = self.trivia(after)?;
        let Some((_, after)) = self.signed(position)? else {
            return Ok(None);
        };
        let position = self.trivia(after)?;
        if self.byte(position)? != Some(b'R') {
            return Ok(None);
        }
        let after = position + 1;
        Ok(u32::try_from(number).ok().map(|number| (number, after)))
    }

    /// An object header `num gen obj` at `start`: the object number and the
    /// position after `obj` if there is one, and how far reading got.
    pub(super) fn header(self, start: usize) -> Result<(Option<(u32, usize)>, usize), Exceeded> {
        let Some((number, after)) = self.signed(start)? else {
            return Ok((None, start));
        };
        let position = self.trivia(after)?;
        let Some((_, after)) = self.signed(position)? else {
            return Ok((None, position));
        };
        let position = self.trivia(after)?;
        let found = u32::try_from(number)
            .ok()
            .filter(|_| self.starts_with(position, b"obj") && position + 3 <= self.end);
        Ok((found.map(|number| (number, position + 3)), position))
    }

    /// Digits at `start` as a number (saturating) and the position after
    /// them; `None` without digits.
    #[inline(always)]
    pub(super) fn unsigned(self, start: usize) -> Result<Option<(u64, usize)>, Exceeded> {
        let mut position = start;
        let mut value = 0_u64;
        while let Some(byte) = self.byte(position)? {
            if !byte.is_ascii_digit() {
                break;
            }
            value = value
                .saturating_mul(10)
                .saturating_add(u64::from(byte - b'0'));
            position += 1;
        }
        Ok((position > start).then_some((value, position)))
    }

    #[inline(always)]
    pub(crate) fn signed(self, start: usize) -> Result<Option<(i64, usize)>, Exceeded> {
        let (negative, digits) = match self.byte(start)? {
            Some(b'-') => (true, start + 1),
            Some(b'+') => (false, start + 1),
            _ => (false, start),
        };
        Ok(self.unsigned(digits)?.map(|(value, after)| {
            let value = i64::try_from(value).unwrap_or(i64::MAX);
            (if negative { -value } else { value }, after)
        }))
    }

    /// A name at `start` (at its `/`) with `#xx` escapes decoded, and the
    /// position after it.
    pub(crate) fn name(self, start: usize) -> Result<(Cow<'a, [u8]>, usize), Exceeded> {
        let end = self.regular(start + 1)?;
        let raw = self.data.get(start + 1..end).unwrap_or_default();
        let Some(first_escape) = raw.iter().position(|&byte| byte == b'#') else {
            return Ok((Cow::Borrowed(raw), end));
        };
        let mut name = Vec::with_capacity(raw.len());
        name.extend_from_slice(&raw[..first_escape]);
        let mut index = first_escape;
        while let Some(&byte) = raw.get(index) {
            let escaped = (byte == b'#')
                .then(|| raw.get(index + 1..index + 3))
                .flatten()
                .and_then(|hex| std::str::from_utf8(hex).ok())
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            if let Some(escaped) = escaped {
                name.push(escaped);
                index += 3;
            } else {
                name.push(byte);
                index += 1;
            }
        }
        Ok((Cow::Owned(name), end))
    }

    /// A value at `start`: a reference as one value, else one object.
    pub(super) fn value(self, start: usize) -> Result<Outcome, Refusal> {
        if let Some((_, after)) = self.reference(start)? {
            return Ok(Outcome::Done(after));
        }
        self.object(start)
    }

    /// The top-level entries of the dictionary at `start` (at its `<<`)
    /// whose keys `keep` selects, with the spans of their values, and how
    /// reading it ended. A key given twice keeps its last value, like
    /// the interpreter's offset map.
    pub(super) fn dict(
        self,
        start: usize,
        keep: impl Fn(&[u8]) -> Option<&'static [u8]>,
    ) -> Result<(Vec<Entry>, Outcome), Refusal> {
        let mut entries: Vec<Entry> = Vec::new();
        let mut position = start + 2;
        loop {
            position = self.trivia(position)?;
            let Some(byte) = self.byte(position)? else {
                return Ok((entries, Outcome::Failed(position)));
            };
            if byte == b'>' && self.byte(position + 1)? == Some(b'>') {
                return Ok((entries, Outcome::Done(position + 2)));
            }
            if byte != b'/' {
                // The interpreter skips what is not a key.
                match self.object(position)? {
                    Outcome::Done(after) => {
                        position = after;
                        continue;
                    }
                    failed @ Outcome::Failed(_) => return Ok((entries, failed)),
                }
            }
            let (key, after) = self.name(position)?;
            let value = self.trivia(after)?;
            let end = match self.value(value)? {
                Outcome::Done(end) => end,
                failed @ Outcome::Failed(_) => return Ok((entries, failed)),
            };
            if let Some(key) = keep(&key) {
                entries.retain(|entry| entry.key != key);
                entries.push(Entry {
                    key,
                    start: value,
                    end,
                });
            }
            position = end;
        }
    }

    /// The items of the array at `start` (at its `[`): references and
    /// dictionaries, the kinds of a page tree's `/Kids`.
    pub(super) fn array_items(
        self,
        start: usize,
        meter: &mut Meter,
        item_cost: u64,
    ) -> Result<Vec<Item>, Refusal> {
        let mut items = Vec::new();
        let mut position = start + 1;
        loop {
            position = self.trivia(position)?;
            let Some(byte) = self.byte(position)? else {
                return Ok(items);
            };
            if byte == b']' {
                return Ok(items);
            }
            meter.charge(item_cost)?;
            if let Some((number, after)) = self.reference(position)? {
                items.push(Item::Reference(number));
                position = after;
                continue;
            }
            if self.starts_with(position, b"<<") {
                items.push(Item::Dict(position));
            }
            match self.object(position)? {
                Outcome::Done(after) => position = after,
                Outcome::Failed(_) => return Ok(items),
            }
        }
    }
}

/// A dictionary entry with the span of its value.
#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub(super) key: &'static [u8],
    pub(super) start: usize,
    pub(super) end: usize,
}

/// An array item the page tree follows.
#[derive(Debug, Clone, Copy)]
pub(super) enum Item {
    Reference(u32),
    /// A direct dictionary at this position.
    Dict(usize),
}

/// A value the model reads from an entry.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    Reference(u32),
    Number(f64),
    Name(Vec<u8>),
    Array(Vec<Value>),
    /// A dictionary at this position.
    Dict(usize),
    Other,
}

impl Value {
    /// The integer the interpreter reads from a number (integral values only).
    pub(super) fn integer(&self) -> Option<i64> {
        match self {
            // Integral and within ±2^53, so the conversion is exact.
            Self::Number(number)
                if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 =>
            {
                Some(*number as i64)
            }
            _ => None,
        }
    }
}

impl Span<'_> {
    /// The value at `start` as far as the model needs it: references,
    /// numbers, names, dictionaries (by position) and arrays of these, at
    /// most `items` array items in total.
    pub(super) fn read_value(self, start: usize, items: &mut usize) -> Result<Value, Refusal> {
        if let Some((number, _)) = self.reference(start)? {
            return Ok(Value::Reference(number));
        }
        let Some(byte) = self.byte(start)? else {
            return Ok(Value::Other);
        };
        Ok(match byte {
            b'/' => Value::Name(self.name(start)?.0.into_owned()),
            b'<' if self.starts_with(start, b"<<") => Value::Dict(start),
            b'[' => {
                let mut values = Vec::new();
                let mut position = start + 1;
                loop {
                    position = self.trivia(position)?;
                    if self.byte(position)?.is_none_or(|byte| byte == b']') {
                        break;
                    }
                    *items = items.checked_sub(1).ok_or(Refusal::Budget)?;
                    let end = match self.value(position)? {
                        Outcome::Done(end) => end,
                        Outcome::Failed(_) => break,
                    };
                    // Nested arrays are not needed: one level is enough
                    // for filter lists and `/W`.
                    let value = match self.byte(position)? {
                        Some(b'[') => Value::Other,
                        _ => self.read_value(position, items)?,
                    };
                    values.push(value);
                    position = end;
                }
                Value::Array(values)
            }
            b'+' | b'-' | b'.' | b'0'..=b'9' => {
                let end = self.regular(start)?;
                self.data
                    .get(start..end)
                    .and_then(|text| std::str::from_utf8(text).ok())
                    .and_then(parse_decimal)
                    .map_or(Value::Other, Value::Number)
            }
            _ => Value::Other,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Refusal, Span, next_scan_stop, starts_object_number};

    #[test]
    fn scan_stops_match_testing_every_position() {
        let samples: [&[u8]; 5] = [
            b"",
            b"12 0 obj <<\n/Type /Page>> endobj 7<<<a1b22<",
            b"<<<<<<99x9 ,0<<",
            b"\x00\xff<9<<0",
            b"abc",
        ];
        for data in samples {
            let mut expected = Vec::new();
            for position in 0..data.len() {
                let dictionary = data[position] == b'<' && data.get(position + 1) == Some(&b'<');
                if dictionary || starts_object_number(data, position) {
                    expected.push(position);
                }
            }
            let mut actual = Vec::new();
            let mut position = 0;
            while position < data.len() {
                position = next_scan_stop(data, position);
                if position < data.len() {
                    actual.push(position);
                }
                position += 1;
            }
            assert_eq!(actual, expected, "{data:?}");
        }
    }

    #[test]
    fn dictionary_keys_keep_the_last_plain_or_escaped_spelling() {
        let data = b"<< /Ty#70e /Catalog /Unknown 0 /Type /Pages >>";
        let result = Span::new(data, 0, u64::MAX)
            .dict(0, |key| (key == b"Type").then_some(b"Type".as_slice()));
        assert!(result.is_ok());
        let entries = result.map(|(entries, _)| entries).unwrap_or_default();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].key, b"Type");
        assert_eq!(&data[entries[0].start..entries[0].end], b"/Pages");
    }

    #[test]
    fn copying_refuses_stream_headers_in_direct_object_spans() {
        for span in [b"<<>> stream\n".as_slice(), b"[<<>> % comment\rstream\r\n]"] {
            assert_eq!(
                Span::new(span, 0, u64::MAX).reject_direct_streams(),
                Err(Refusal::DirectStream)
            );
        }
    }

    #[test]
    fn copying_accepts_references_and_stream_words_in_strings_or_comments() {
        let span = b"<< /Text (<<>> stream\n) /Reference 5 0 R % <<>> stream\r\n>>";
        assert_eq!(Span::new(span, 0, u64::MAX).reject_direct_streams(), Ok(()));
    }
}
