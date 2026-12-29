//! Direct PDF values borrow ranges through shared buffers. Indirect values
//! resolve through the document index only when the caller accesses them.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use crate::number::parse_decimal;

use super::content;
use super::filters;
use super::lexer::{Outcome, Span, is_white};
use super::meter::Meter;
use super::stream_end::{StreamEnd, StreamEnds};
use super::xref::Index;

/// Shared bytes with the ends of the streams found in them.
#[derive(Debug)]
pub(crate) struct Buffer {
    pub(crate) data: Arc<Vec<u8>>,
    stream_ends: Mutex<StreamEnds>,
}

impl Buffer {
    pub(crate) fn new(data: Arc<Vec<u8>>) -> Arc<Self> {
        Arc::new(Self {
            data,
            stream_ends: Mutex::default(),
        })
    }

    /// Where the data ends that starts at `start` and should be `length` bytes long.
    pub(crate) fn stream_end(&self, start: usize, length: Option<usize>) -> Option<StreamEnd> {
        self.stream_ends
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .find(&self.data, start, length)
    }

    /// The bytes searched for the ends of streams so far.
    #[cfg(test)]
    pub(crate) fn searched(&self) -> usize {
        self.stream_ends
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .searched()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Bytes {
    buffer: Arc<Buffer>,
    pub(crate) range: Range<usize>,
}

impl Bytes {
    pub(crate) fn new(buffer: Arc<Buffer>) -> Self {
        Self {
            range: 0..buffer.data.len(),
            buffer,
        }
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.buffer.data[self.range.clone()]
    }

    pub(crate) fn slice(&self, range: Range<usize>) -> Option<Self> {
        self.data().get(range.clone())?;
        Some(Self {
            buffer: self.buffer.clone(),
            range: self.range.start + range.start..self.range.start + range.end,
        })
    }

    pub(crate) fn from_tail(buffer: Arc<Buffer>, start: usize) -> Option<Self> {
        if start > buffer.data.len() {
            return None;
        }
        Some(Self {
            range: start..buffer.data.len(),
            buffer,
        })
    }

    pub(crate) fn tail(&self, start: usize) -> Option<Self> {
        self.slice(start..self.range.len())
    }

    /// The data of a stream that starts at `start` and should be `length` bytes long.
    fn stream(&self, start: usize, length: Option<usize>) -> Option<Self> {
        let start = self.range.start.checked_add(start)?;
        let end = self
            .buffer
            .stream_end(start, length)
            .filter(|end| end.after <= self.range.end)?;
        Some(Self {
            buffer: self.buffer.clone(),
            range: start..end.data,
        })
    }
}

/// An indirect object's number and generation.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ObjRef {
    /// Object number in the cross-reference table.
    pub obj_number: u32,
    /// Generation used to distinguish successive objects at the same number.
    pub generation: i32,
}

/// A value that is either written in place or referenced as an indirect object.
#[derive(Clone, Debug)]
pub enum MaybeRef<T> {
    /// A reference to an indirect object.
    Ref(ObjRef),
    /// A value written in place.
    NotRef(T),
}

/// A parsed PDF object.
#[derive(Clone, Debug)]
pub enum Object {
    /// The null object.
    Null,
    /// A boolean.
    Boolean(bool),
    /// An integer or real number.
    Number(f64),
    /// A name without its leading slash and with `#` escapes decoded.
    Name(Vec<u8>),
    /// A literal or hexadecimal string as decoded bytes.
    String(Vec<u8>),
    /// An array whose items are parsed on access.
    Array(Array),
    /// A dictionary whose values are parsed on access.
    Dict(Dict),
    /// A stream with its dictionary and encoded data.
    Stream(Stream),
}

/// Conversion from a parsed [`Object`] into a more specific type.
pub trait FromObject: Sized {
    /// Converts `value`, or returns `None` if it has another type.
    fn from_object(value: Object) -> Option<Self>;
}

impl FromObject for Object {
    fn from_object(value: Object) -> Option<Self> {
        Some(value)
    }
}

macro_rules! from_variant {
    ($ty:ty, $variant:ident) => {
        impl FromObject for $ty {
            fn from_object(value: Object) -> Option<Self> {
                if let Object::$variant(value) = value {
                    Some(value)
                } else {
                    None
                }
            }
        }
    };
}

from_variant!(Array, Array);
from_variant!(Dict, Dict);
from_variant!(Stream, Stream);
from_variant!(Vec<u8>, Name);
from_variant!(f64, Number);

macro_rules! from_integer {
    ($ty:ty) => {
        impl FromObject for $ty {
            fn from_object(value: Object) -> Option<Self> {
                let number = f64::from_object(value)?;
                if number.fract() != 0.0 || number.abs() >= 9_007_199_254_740_992.0 {
                    return None;
                }
                Self::try_from(number as i64).ok()
            }
        }
    };
}

from_integer!(u8);
from_integer!(u32);
from_integer!(usize);
from_integer!(i32);
from_integer!(i64);

impl Object {
    /// Returns the dictionary of a dictionary object.
    pub fn into_dict(self) -> Option<Dict> {
        Dict::from_object(self)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Context {
    pub(crate) index: Option<Arc<Index>>,
    pub(crate) owner: Option<ObjRef>,
}

impl MaybeRef<Object> {
    fn resolve<T: FromObject>(self, context: &Context) -> Option<T> {
        match self {
            Self::Ref(id) => context.index.as_ref()?.get(id),
            Self::NotRef(value) => T::from_object(value),
        }
    }
}

/// A PDF dictionary with direct access to its encoded fields.
#[derive(Clone, Debug, Default)]
pub struct Dict(Option<Arc<Dictionary>>);

#[derive(Debug)]
struct Dictionary {
    source: Bytes,
    fields: BTreeMap<Vec<u8>, Range<usize>>,
    context: Context,
}

impl Dict {
    pub(crate) fn from_bytes(data: &[u8]) -> Option<Self> {
        let bytes = Bytes::new(Buffer::new(Arc::new(data.to_vec())));
        Self::parse(bytes, Context::default())
    }

    #[cfg(feature = "viewer")]
    pub(crate) fn with_index(&self, index: Arc<Index>) -> Self {
        let Some(dict) = self.0.as_ref() else {
            return Self(None);
        };
        Self(Some(Arc::new(Dictionary {
            source: dict.source.clone(),
            fields: dict.fields.clone(),
            context: Context {
                index: Some(index),
                owner: dict.context.owner,
            },
        })))
    }

    fn parse(source: Bytes, context: Context) -> Option<Self> {
        let mut fields = BTreeMap::new();
        let end = dictionary_fields(source.data(), |name, value| {
            fields.insert(name.into_owned(), value);
        })?;
        let source = source.slice(0..end)?;
        Some(Self(Some(Arc::new(Dictionary {
            source,
            fields,
            context,
        }))))
    }

    /// Returns the original encoded dictionary.
    pub fn data(&self) -> &[u8] {
        self.0.as_ref().map_or(&[], |dict| dict.source.data())
    }
    /// Returns whether the dictionary has no entries.
    pub fn is_empty(&self) -> bool {
        self.0.as_ref().is_none_or(|dict| dict.fields.is_empty())
    }

    /// Returns the reference stored under `key`, if the value is an indirect reference.
    pub fn get_ref(&self, key: &[u8]) -> Option<ObjRef> {
        let dict = self.0.as_ref()?;
        let bytes = dict.source.data().get(dict.fields.get(key)?.clone())?;
        reference(bytes, 0).map(|(id, _)| id)
    }

    /// Returns the value under `key` without resolving an indirect reference.
    pub fn get_raw<T: FromObject>(&self, key: &[u8]) -> Option<MaybeRef<T>> {
        let dict = self.0.as_ref()?;
        match parse(
            dict.source.slice(dict.fields.get(key)?.clone())?,
            &dict.context,
            false,
        )? {
            MaybeRef::Ref(id) => Some(MaybeRef::Ref(id)),
            MaybeRef::NotRef(value) => Some(MaybeRef::NotRef(T::from_object(value)?)),
        }
    }

    /// Returns the value under `key`, resolving an indirect reference.
    pub fn get<T: FromObject>(&self, key: &[u8]) -> Option<T> {
        self.get_raw::<Object>(key)?
            .resolve(&self.0.as_ref()?.context)
    }

    /// Returns the indirect object containing this dictionary.
    pub fn owner(&self) -> Option<ObjRef> {
        self.0.as_ref()?.context.owner
    }

    /// Indexed key names and offsets for the native interpreter's typed view.
    pub fn field_offsets(&self) -> impl Iterator<Item = (&[u8], usize)> {
        self.0.iter().flat_map(|dict| {
            dict.fields
                .iter()
                .map(|(key, value)| (key.as_slice(), value.start))
        })
    }

    /// Returns the keys in the order the dictionary indexes them.
    pub fn keys(&self) -> impl Iterator<Item = &[u8]> {
        self.0
            .iter()
            .flat_map(|dict| dict.fields.keys().map(Vec::as_slice))
    }

    /// Returns whether the entry under `key` is a PDF name equal to `expected`,
    /// avoiding heap allocation for direct unescaped names.
    pub fn name_eq(&self, key: &[u8], expected: &[u8]) -> bool {
        let Some(dict) = self.0.as_ref() else {
            return false;
        };
        let Some(range) = dict.fields.get(key) else {
            return false;
        };
        let Some(raw) = dict.source.data().get(range.clone()) else {
            return false;
        };
        if let Some(rest) = raw.strip_prefix(b"/")
            && !rest.contains(&b'#')
        {
            return rest == expected;
        }
        self.get::<Vec<u8>>(key).as_deref() == Some(expected)
    }

    /// Returns every entry without resolving indirect references, iterating the
    /// underlying map directly without repeated key lookups.
    pub(crate) fn raw_entries(&self) -> impl Iterator<Item = (&[u8], Option<MaybeRef<Object>>)> {
        self.0.iter().flat_map(|dict| {
            dict.fields.iter().map(|(key, range)| {
                let value = dict
                    .source
                    .slice(range.clone())
                    .and_then(|bytes| parse(bytes, &dict.context, false));
                (key.as_slice(), value)
            })
        })
    }

    /// Returns every entry without resolving indirect references.
    pub fn entries(&self) -> impl Iterator<Item = (&[u8], MaybeRef<Object>)> {
        self.raw_entries()
            .filter_map(|(key, value)| Some((key, value?)))
    }
}

/// Visit direct dictionary values without resolving references. Consumers can index
/// the same spans in their native object representation, including escaped keys.
pub fn dictionary_fields<'a>(
    data: &'a [u8],
    mut field: impl FnMut(Cow<'a, [u8]>, Range<usize>),
) -> Option<usize> {
    let lex = Span::new(data, 0, u64::MAX);
    if !data.starts_with(b"<<") {
        return None;
    }
    let mut at = 2;
    loop {
        at = lex.trivia(at).ok()?;
        if data.get(at..)?.starts_with(b">>") {
            return Some(at + 2);
        }
        if data.get(at) != Some(&b'/') {
            at = complete(lex.object(at).ok()?)?;
            continue;
        }
        let (key, after) = lex.name(at).ok()?;
        let start = lex.trivia(after).ok()?;
        let end = complete(lex.value(start).ok()?)?;
        field(key, start..end);
        at = end;
    }
}

/// Finds the end of a direct array using the typed reader's number grammar.
pub fn array_extent(data: &[u8], number_len: impl Fn(&[u8]) -> Option<usize>) -> Option<usize> {
    if !data.starts_with(b"[") {
        return None;
    }
    let lex = Span::new(data, 0, u64::MAX);
    let (outcome, _) = lex
        .object_extent(0, false, |at| {
            let len = number_len(&data[at..]).ok_or(super::decode::Refusal::Structure(
                "invalid number in typed PDF array",
            ))?;
            Ok(at + len)
        })
        .ok()?;
    complete(outcome)
}

/// A PDF array whose items are parsed on access.
#[derive(Clone, Debug)]
pub struct Array {
    source: Bytes,
    context: Context,
}

impl Array {
    /// Returns the original encoded array.
    pub fn data(&self) -> &[u8] {
        self.source.data()
    }

    /// Returns the items without resolving indirect references.
    pub fn raw_iter(&self) -> impl Iterator<Item = MaybeRef<Object>> + use<> {
        let source = self.source.clone();
        let context = self.context.clone();
        let mut offset = 0;
        std::iter::from_fn(move || {
            let lex = Span::new(source.data(), 0, u64::MAX);
            let start = lex.trivia(offset).ok()?;
            let end = complete(lex.value(start).ok()?)?;
            offset = end;
            parse(source.slice(start..end)?, &context, false)
        })
    }

    /// Returns the items that convert to `T`, resolving indirect references.
    pub fn iter<T: FromObject>(&self) -> impl Iterator<Item = T> + use<T> {
        let context = self.context.clone();
        self.raw_iter()
            .filter_map(move |value| value.resolve(&context))
    }
}

/// A PDF stream with its dictionary and encoded data.
#[derive(Clone, Debug)]
pub struct Stream {
    dict: Dict,
    bytes: Bytes,
}

impl Stream {
    /// Returns the stream dictionary.
    pub fn dict(&self) -> &Dict {
        &self.dict
    }
    /// Returns the encoded data, before any filter.
    pub fn raw_data(&self) -> &[u8] {
        self.bytes.data()
    }
    pub(crate) fn raw_end(&self) -> usize {
        self.bytes.range.end
    }

    /// Returns whether the filter chain starts with a `Crypt` filter.
    pub fn leading_crypt(&self) -> bool {
        content::chain(&self.dict, &mut Meter::new(u64::MAX))
            .ok()
            .and_then(|chain| chain.first().copied())
            .is_some_and(|(filter, _)| filter == super::decode::Filter::Crypt)
    }

    pub(crate) fn decoded(&self) -> Option<Vec<u8>> {
        if matches!(
            self.dict.get::<Object>(b"F"),
            Some(Object::Dict(_) | Object::String(_))
        ) {
            return None;
        }
        let filters = content::chain(&self.dict, &mut Meter::new(u64::MAX)).ok()?;
        filters::decode(self.raw_data(), &filters)
    }
}

pub(super) fn complete(outcome: Outcome) -> Option<usize> {
    if let Outcome::Done(end) = outcome {
        Some(end)
    } else {
        None
    }
}

pub(crate) fn identifier(data: &[u8], start: usize, tag: &[u8]) -> Option<(ObjRef, usize)> {
    let lex = Span::new(data, start, u64::MAX);
    let (number, after) = lex.signed(start).ok()??;
    let (generation, after) = lex.signed(lex.trivia(after).ok()?).ok()??;
    let at = lex.trivia(after).ok()?;
    if !data.get(at..)?.starts_with(tag) {
        return None;
    }
    Some((
        ObjRef {
            obj_number: number.try_into().ok()?,
            generation: generation.try_into().ok()?,
        },
        at + tag.len(),
    ))
}

fn reference(data: &[u8], start: usize) -> Option<(ObjRef, usize)> {
    identifier(data, start, b"R")
}

pub(super) fn parse(bytes: Bytes, context: &Context, indirect: bool) -> Option<MaybeRef<Object>> {
    let data = bytes.data();
    let lex = Span::new(data, 0, u64::MAX);
    let start = lex.trivia(0).ok()?;
    if let Some((id, _)) = reference(data, start) {
        return Some(MaybeRef::Ref(id));
    }
    let end = complete(lex.object(start).ok()?)?;
    let token = data.get(start..end)?;
    let value = match *token.first()? {
        b'/' => Object::Name(lex.name(start).ok()?.0.into_owned()),
        b'(' => Object::String(literal(token)?),
        b'<' if token.starts_with(b"<<") => {
            let dict = Dict::parse(bytes.slice(start..end)?, context.clone())?;
            if indirect && let Some(stream) = lex.stream_start(lex.trivia(end).ok()?) {
                let length = match dict.get_raw::<usize>(b"Length") {
                    Some(MaybeRef::NotRef(n)) => Some(n),
                    Some(MaybeRef::Ref(id)) => {
                        context.index.as_ref().and_then(|index| index.integer(id))
                    }
                    None => None,
                };
                Object::Stream(Stream {
                    dict,
                    bytes: bytes.stream(stream, length)?,
                })
            } else {
                Object::Dict(dict)
            }
        }
        b'<' => Object::String(hex(&token[1..token.len() - 1])?),
        b'[' => Object::Array(Array {
            source: bytes.slice(start + 1..end - 1)?,
            context: context.clone(),
        }),
        _ if token == b"null" => Object::Null,
        _ if token == b"true" => Object::Boolean(true),
        _ if token == b"false" => Object::Boolean(false),
        b'+' | b'-' if token.len() == 1 => Object::Number(0.0),
        b'.' | b'+' | b'-' | b'0'..=b'9' => {
            let number = parse_decimal(std::str::from_utf8(token).ok()?)?;
            if !number.is_finite() {
                return None;
            }
            Object::Number(number)
        }
        b'n' | b't' | b'f' => return None,
        // Readers encounter stray content operators in otherwise usable arrays.
        _ => Object::Null,
    };
    Some(MaybeRef::NotRef(value))
}

pub(crate) fn hex(data: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut high = None;
    for &byte in data.iter().filter(|&&b| !is_white(b)) {
        let digit = char::from(byte).to_digit(16)? as u8;
        if let Some(half) = high.take() {
            bytes.push(half | digit);
        } else {
            high = Some(digit << 4);
        }
    }
    bytes.extend(high);
    Some(bytes)
}

/// The bytes of a literal string with its parentheses.
pub(crate) fn literal(token: &[u8]) -> Option<Vec<u8>> {
    let raw = token.get(1..token.len() - 1)?;
    let mut bytes = Vec::new();
    let mut iter = raw.iter().copied().peekable();
    while let Some(byte) = iter.next() {
        let decoded = match byte {
            b'\r' => {
                iter.next_if_eq(&b'\n');
                b'\n'
            }
            b'\\' => match iter.next()? {
                b'n' => b'\n',
                b'r' => b'\r',
                b't' => b'\t',
                b'b' => 8,
                b'f' => 12,
                b'\r' => {
                    iter.next_if_eq(&b'\n');
                    continue;
                }
                b'\n' => continue,
                first @ b'0'..=b'7' => {
                    let mut value = first - b'0';
                    for _ in 0..2 {
                        let Some(byte) = iter.next_if(|b| matches!(b, b'0'..=b'7')) else {
                            break;
                        };
                        value = value.wrapping_mul(8).wrapping_add(byte - b'0');
                    }
                    value
                }
                other => other,
            },
            other => other,
        };
        bytes.push(decoded);
    }
    Some(bytes)
}
