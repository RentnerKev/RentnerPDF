use std::io::Write;
use std::ops::{Deref, DerefMut};

use super::Filter;
use super::integer::IntegerBuffer;
use super::real::RealBuffer;
use crate::data::Data;

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub pretty: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { pretty: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limits {
    real: f32,
    name_len: usize,
    str_len: usize,
    array_len: usize,
    dict_entries: usize,
}

impl Limits {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn real(&self) -> f32 {
        self.real
    }

    pub fn name_len(&self) -> usize {
        self.name_len
    }

    pub fn str_len(&self) -> usize {
        self.str_len
    }

    pub fn array_len(&self) -> usize {
        self.array_len
    }

    pub fn dict_entries(&self) -> usize {
        self.dict_entries
    }

    pub fn merge(&mut self, other: &Self) {
        self.real = self.real.max(other.real);
        self.name_len = self.name_len.max(other.name_len);
        self.str_len = self.str_len.max(other.str_len);
        self.array_len = self.array_len.max(other.array_len);
        self.dict_entries = self.dict_entries.max(other.dict_entries);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reference {
    pub(crate) offset: usize,
    pub(crate) end: usize,
    pub(crate) id: Ref,
    pub(crate) header: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Buf {
    pub(crate) bytes: Vec<u8>,
    pub(crate) references: Vec<Reference>,
    /// Bytes that belong at these offsets of `bytes`, in ascending order.
    pub(crate) shared: Vec<(usize, Data)>,
    pub(crate) limits: Limits,
}

impl Buf {
    pub(crate) fn with_capacity(capacity: usize) -> Self {
        Self::with_buffer(Vec::with_capacity(capacity))
    }

    pub(crate) fn with_buffer(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            ..Self::default()
        }
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.bytes
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    pub(crate) fn raw(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    pub(crate) fn token(&mut self, bytes: &[u8]) {
        if self.bytes.last().is_some_and(|&last| regular(last))
            && bytes.first().is_some_and(|&first| regular(first))
        {
            self.bytes.push(b' ');
        }
        self.raw(bytes);
    }

    pub(crate) fn indent(&mut self, nesting: usize) {
        self.bytes.push(b'\n');
        self.bytes.resize(self.bytes.len() + 2 * nesting, b' ');
    }

    pub(crate) fn ends_in_regular_token(&self) -> bool {
        self.bytes.last().is_some_and(|&last| regular(last))
    }

    pub(crate) fn array_length(&mut self, count: usize) {
        self.limits.array_len = self.limits.array_len.max(count);
    }

    #[inline]
    pub(crate) fn record_real(&mut self, abs_value: f32) {
        self.limits.real = self.limits.real.max(abs_value);
    }

    pub(crate) fn reference(&mut self, id: Ref, header: bool) {
        if self.bytes.last().is_some_and(|&byte| regular(byte)) {
            self.bytes.push(b' ');
        }
        let offset = self.bytes.len();
        self.raw(IntegerBuffer::default().format_signed(id.0));
        self.references.push(Reference {
            offset,
            end: self.bytes.len(),
            id,
            header,
        });
        self.raw(if header { b" 0 obj\n" } else { b" 0 R" });
    }

    pub(crate) fn hex_byte(&mut self, byte: u8) {
        const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
        self.bytes.push(DIGITS[usize::from(byte >> 4)]);
        self.bytes.push(DIGITS[usize::from(byte & 15)]);
    }
}

impl Deref for Buf {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.as_slice()
    }
}

fn regular(byte: u8) -> bool {
    !matches!(
        byte,
        0 | 9
            | 10
            | 12
            | 13
            | b' '
            | b'('
            | b')'
            | b'<'
            | b'>'
            | b'['
            | b']'
            | b'{'
            | b'}'
            | b'/'
            | b'%'
    )
}

pub trait Primitive {
    #[doc(hidden)]
    fn write_to(&self, out: &mut Buf);
}

impl<T: Primitive + ?Sized> Primitive for &T {
    fn write_to(&self, out: &mut Buf) {
        (*self).write_to(out);
    }
}

macro_rules! integer {
    ($format:ident; $($type:ty),+ $(,)?) => {$(
        impl Primitive for $type {
            fn write_to(&self, out: &mut Buf) {
                out.token(IntegerBuffer::default().$format(*self));
            }
        }
    )+};
}

integer!(format_signed; i16, i32, i64);
integer!(format_unsigned; u8, u16, u32);

impl Primitive for usize {
    fn write_to(&self, out: &mut Buf) {
        out.token(IntegerBuffer::default().format_unsigned(*self as u64));
    }
}

impl Primitive for bool {
    fn write_to(&self, out: &mut Buf) {
        out.token(if *self { b"true" } else { b"false" });
    }
}

impl Primitive for f32 {
    fn write_to(&self, out: &mut Buf) {
        if !self.is_finite() {
            out.limits.real = f32::INFINITY;
            out.token(b"0");
        } else if self.fract() == 0.0 && *self >= i32::MIN as f32 && *self < 2_147_483_648.0 {
            (*self as i32).write_to(out);
        } else {
            out.limits.real = out.limits.real.max(self.abs());
            if let Some(text) = RealBuffer::default().format_finite(*self) {
                out.token(text);
            } else {
                // PDF reals use decimal notation. Display expands what Ryū
                // would write with an exponent.
                if out.bytes.last().is_some_and(|&last| regular(last)) {
                    out.bytes.push(b' ');
                }
                let _ = write!(out.bytes, "{self}");
            }
        }
    }
}

impl<T: Primitive, const N: usize> Primitive for [T; N] {
    fn write_to(&self, out: &mut Buf) {
        out.raw(b"[");
        for value in self {
            value.write_to(out);
        }
        out.raw(b"]");
        out.array_length(N);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ref(i32);

impl Ref {
    pub const fn new(id: i32) -> Self {
        assert!(id > 0, "PDF object numbers start at one");
        Self(id)
    }

    pub const fn get(self) -> i32 {
        self.0
    }

    pub const fn next(self) -> Self {
        Self::new(self.0 + 1)
    }

    pub fn bump(&mut self) -> Self {
        let id = *self;
        *self = id.next();
        id
    }
}

impl Primitive for Ref {
    fn write_to(&self, out: &mut Buf) {
        out.reference(*self, false);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Name<'a>(pub &'a [u8]);

impl Primitive for Name<'_> {
    fn write_to(&self, out: &mut Buf) {
        out.limits.name_len = out.limits.name_len.max(self.0.len());
        out.bytes.push(b'/');
        for &byte in self.0 {
            if byte.is_ascii_graphic() && byte != b'#' && regular(byte) {
                out.bytes.push(byte);
            } else {
                out.bytes.push(b'#');
                out.hex_byte(byte);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Str<'a>(pub &'a [u8]);

/// An encoded glyph string in a PDF content stream.
///
/// Uses a compact 8-bit literal string (`(...)`, escaping only `\`, `(`, `)`,
/// `\r`, and `\n` per PDF 32000-1 §7.3.4.2) inside compressed non-ASCII
/// streams, and hexadecimal notation (`<...>`) when ASCII compatibility or
/// readable uncompressed streams are requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphStr<'a> {
    pub bytes: &'a [u8],
    pub binary: bool,
}

#[inline(always)]
fn push_escaped_glyph_byte(out: &mut Vec<u8>, byte: u8) {
    match byte {
        b'(' | b')' | b'\\' => {
            out.push(b'\\');
            out.push(byte);
        }
        b'\n' => out.extend_from_slice(br"\n"),
        b'\r' => out.extend_from_slice(br"\r"),
        _ => out.push(byte),
    }
}

impl Primitive for GlyphStr<'_> {
    fn write_to(&self, out: &mut Buf) {
        out.limits.str_len = out.limits.str_len.max(self.bytes.len());
        if self.binary {
            out.bytes.reserve(self.bytes.len() + 4);
            out.bytes.push(b'(');
            for &byte in self.bytes {
                push_escaped_glyph_byte(&mut out.bytes, byte);
            }
            out.bytes.push(b')');
        } else {
            out.bytes.reserve(self.bytes.len() * 2 + 2);
            out.bytes.push(b'<');
            for &byte in self.bytes {
                out.hex_byte(byte);
            }
            out.bytes.push(b'>');
        }
    }
}

/// Big-endian 16-bit CIDs encoded directly as a PDF glyph string without an
/// intermediate byte buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CidStr<'a> {
    pub cids: &'a [u16],
    pub binary: bool,
}

impl Primitive for CidStr<'_> {
    fn write_to(&self, out: &mut Buf) {
        let byte_len = self.cids.len().saturating_mul(2);
        out.limits.str_len = out.limits.str_len.max(byte_len);
        if self.binary {
            out.bytes.reserve(byte_len + 8);
            out.bytes.push(b'(');
            for &cid in self.cids {
                let hi = (cid >> 8) as u8;
                let lo = cid as u8;
                if hi == 0 {
                    out.bytes.push(0);
                } else {
                    push_escaped_glyph_byte(&mut out.bytes, hi);
                }
                push_escaped_glyph_byte(&mut out.bytes, lo);
            }
            out.bytes.push(b')');
        } else {
            const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
            out.bytes.reserve(byte_len.saturating_mul(2) + 2);
            out.bytes.push(b'<');
            for &cid in self.cids {
                let hi = (cid >> 8) as u8;
                let lo = cid as u8;
                out.bytes.extend_from_slice(&[
                    DIGITS[usize::from(hi >> 4)],
                    DIGITS[usize::from(hi & 15)],
                    DIGITS[usize::from(lo >> 4)],
                    DIGITS[usize::from(lo & 15)],
                ]);
            }
            out.bytes.push(b'>');
        }
    }
}

impl Primitive for Str<'_> {
    fn write_to(&self, out: &mut Buf) {
        out.limits.str_len = out.limits.str_len.max(self.0.len());
        // ASCII strings are readable in a PDF inspector. Binary strings
        // use hexadecimal notation to preserve arbitrary byte values.
        if self.0.is_ascii() {
            out.bytes.reserve(self.0.len() + 2);
            out.bytes.push(b'(');
            for &byte in self.0 {
                match byte {
                    b'(' | b')' | b'\\' => out.raw(&[b'\\', byte]),
                    b'\n' => out.raw(br"\n"),
                    b'\r' => out.raw(br"\r"),
                    b'\t' => out.raw(br"\t"),
                    8 => out.raw(br"\b"),
                    12 => out.raw(br"\f"),
                    b' '..=b'~' => out.bytes.push(byte),
                    _ => out.raw(&[
                        b'\\',
                        b'0' + (byte >> 6),
                        b'0' + ((byte >> 3) & 7),
                        b'0' + (byte & 7),
                    ]),
                }
            }
            out.bytes.push(b')');
        } else {
            out.bytes.push(b'<');
            for &byte in self.0 {
                out.hex_byte(byte);
            }
            out.bytes.push(b'>');
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextStr<'a>(pub &'a str);

impl Primitive for TextStr<'_> {
    fn write_to(&self, out: &mut Buf) {
        if self.0.is_ascii() {
            Str(self.0.as_bytes()).write_to(out);
        } else {
            out.raw(b"<FEFF");
            let mut bytes = 2;
            for unit in self.0.encode_utf16() {
                for byte in unit.to_be_bytes() {
                    out.hex_byte(byte);
                }
                bytes += 2;
            }
            out.bytes.push(b'>');
            out.limits.str_len = out.limits.str_len.max(bytes);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Null;

impl Primitive for Null {
    fn write_to(&self, out: &mut Buf) {
        out.token(b"null");
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl Rect {
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }
}

impl Primitive for Rect {
    fn write_to(&self, out: &mut Buf) {
        [self.x1, self.y1, self.x2, self.y2].write_to(out);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    year: u16,
    fields: [Option<u8>; 5],
    offset: Option<i8>,
    offset_minutes: u8,
}

impl Date {
    pub const fn new(year: u16) -> Self {
        Self {
            year,
            fields: [None; 5],
            offset: None,
            offset_minutes: 0,
        }
    }

    pub fn month(mut self, value: u8) -> Self {
        self.fields[0] = Some(value);
        self
    }

    pub fn day(mut self, value: u8) -> Self {
        self.fields[1] = Some(value);
        self
    }

    pub fn hour(mut self, value: u8) -> Self {
        self.fields[2] = Some(value);
        self
    }

    pub fn minute(mut self, value: u8) -> Self {
        self.fields[3] = Some(value);
        self
    }

    pub fn second(mut self, value: u8) -> Self {
        self.fields[4] = Some(value);
        self
    }

    pub fn utc_offset_hour(mut self, value: i8) -> Self {
        self.offset = Some(value);
        self
    }

    pub fn utc_offset_minute(mut self, value: u8) -> Self {
        self.offset_minutes = value;
        self
    }
}

impl Primitive for Date {
    fn write_to(&self, out: &mut Buf) {
        let mut date = format!("D:{:04}", self.year);
        use std::fmt::Write as _;
        for field in self.fields.into_iter().map_while(|field| field) {
            let _ = write!(date, "{field:02}");
        }
        if let Some(hours) = self.offset {
            if hours == 0 && self.offset_minutes == 0 {
                date.push('Z');
            } else {
                let sign = if hours < 0 { '-' } else { '+' };
                let _ = write!(
                    date,
                    "{sign}{:02}'{:02}",
                    hours.unsigned_abs(),
                    self.offset_minutes
                );
            }
        }
        Str(date.as_bytes()).write_to(out);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum End<'a> {
    Value,
    Object,
    Stream(&'a [u8]),
    /// A stream whose bytes are copied only when the file is written.
    SharedStream(&'a Data),
}

impl End<'_> {
    fn finish(self, out: &mut Buf, settings: Settings) {
        match self {
            Self::Value | Self::Object => {}
            Self::Stream(bytes) => {
                out.raw(b"\nstream\n");
                out.raw(bytes);
                out.raw(b"\nendstream");
            }
            Self::SharedStream(bytes) => {
                out.raw(b"\nstream\n");
                out.shared.push((out.bytes.len(), bytes.clone()));
                out.raw(b"\nendstream");
            }
        }
        if !matches!(self, Self::Value) {
            out.raw(b"\nendobj\n");
            if settings.pretty {
                out.raw(b"\n");
            }
        }
    }
}

pub struct Obj<'a> {
    buf: &'a mut Buf,
    settings: Settings,
    nesting: usize,
    end: End<'a>,
}

impl<'a> Obj<'a> {
    pub(crate) fn new(buf: &'a mut Buf, settings: Settings, nesting: usize, end: End<'a>) -> Self {
        Self {
            buf,
            settings,
            nesting,
            end,
        }
    }

    pub fn primitive(self, value: impl Primitive) {
        value.write_to(self.buf);
        self.end.finish(self.buf, self.settings);
    }

    pub fn array(self) -> Array<'a> {
        self.buf.raw(b"[");
        Array {
            obj: self,
            items: 0,
        }
    }

    pub fn dict(self) -> Dict<'a> {
        self.buf.raw(b"<<");
        Dict {
            obj: self,
            entries: 0,
        }
    }

    pub fn start<W: Writer<'a>>(self) -> W {
        W::start(self)
    }
}

pub trait Writer<'a>: Sized {
    fn start(obj: Obj<'a>) -> Self;
}

pub trait Finish: Sized {
    fn finish(self) {}
}

impl<T> Finish for T {}

pub struct Array<'a> {
    obj: Obj<'a>,
    items: usize,
}

impl<'a> Writer<'a> for Array<'a> {
    fn start(obj: Obj<'a>) -> Self {
        obj.array()
    }
}

impl Array<'_> {
    pub fn push(&mut self) -> Obj<'_> {
        if self.obj.settings.pretty && self.items != 0 {
            self.obj.buf.bytes.push(b' ');
        }
        self.items += 1;
        Obj::new(
            self.obj.buf,
            self.obj.settings,
            self.obj.nesting,
            End::Value,
        )
    }

    pub fn item(&mut self, value: impl Primitive) -> &mut Self {
        self.push().primitive(value);
        self
    }

    pub fn items<T: Primitive>(&mut self, values: impl IntoIterator<Item = T>) -> &mut Self {
        for value in values {
            self.item(value);
        }
        self
    }
}

impl Drop for Array<'_> {
    fn drop(&mut self) {
        self.obj.buf.raw(b"]");
        self.obj.buf.array_length(self.items);
        self.obj.end.finish(self.obj.buf, self.obj.settings);
    }
}

pub struct Dict<'a> {
    obj: Obj<'a>,
    entries: usize,
}

impl<'a> Writer<'a> for Dict<'a> {
    fn start(obj: Obj<'a>) -> Self {
        obj.dict()
    }
}

impl Dict<'_> {
    pub fn insert(&mut self, key: Name<'_>) -> Obj<'_> {
        let Obj {
            buf,
            settings,
            nesting,
            ..
        } = &mut self.obj;
        if settings.pretty {
            buf.indent(*nesting + 1);
        }
        key.write_to(buf);
        if settings.pretty {
            buf.bytes.push(b' ');
        }
        self.entries += 1;
        Obj::new(buf, *settings, *nesting + 1, End::Value)
    }

    pub fn pair(&mut self, key: Name<'_>, value: impl Primitive) -> &mut Self {
        self.insert(key).primitive(value);
        self
    }
}

impl Drop for Dict<'_> {
    fn drop(&mut self) {
        if self.obj.settings.pretty && self.entries != 0 {
            self.obj.buf.indent(self.obj.nesting);
        }
        self.obj.buf.raw(b">>");
        self.obj.buf.limits.dict_entries = self.obj.buf.limits.dict_entries.max(self.entries);
        self.obj.end.finish(self.obj.buf, self.obj.settings);
    }
}

pub struct Stream<'a>(Dict<'a>);

impl<'a> Stream<'a> {
    pub(crate) fn new(buf: &'a mut Buf, settings: Settings, bytes: &'a [u8]) -> Self {
        Self::ending_with(buf, settings, End::Stream(bytes), bytes.len())
    }

    pub(crate) fn shared(buf: &'a mut Buf, settings: Settings, bytes: &'a Data) -> Self {
        let length = bytes.as_ref().len();
        Self::ending_with(buf, settings, End::SharedStream(bytes), length)
    }

    fn ending_with(buf: &'a mut Buf, settings: Settings, end: End<'a>, length: usize) -> Self {
        let mut dict = Obj::new(buf, settings, 0, end).dict();
        dict.pair(Name(b"Length"), length);
        Self(dict)
    }

    pub fn filter(&mut self, filter: Filter) -> &mut Self {
        self.pair(Name(b"Filter"), filter);
        self
    }
}

impl<'a> Deref for Stream<'a> {
    type Target = Dict<'a>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Stream<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
