//! The IR's typed JSON reader. The cursor preserves source order and duplicate
//! members so the converters can validate them at the field.

mod number;
mod string;
mod value;

use std::borrow::Cow;

pub(crate) use string::{quote, write_quoted};
pub(crate) use value::BufferedValue;

// The IR's JSON nesting limit includes the root container.
const MAX_CONTAINERS: u8 = 127;

pub(crate) trait ReadJson: Sized {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError>;
}

pub(crate) trait Keyword: Sized {
    const NAMES: &'static [&'static str];

    fn from_name(name: &str) -> Option<Self>;

    /// Like `from_name`; the error lists the names.
    fn from_keyword(name: &str) -> Result<Self, String> {
        Self::from_name(name).ok_or_else(|| invalid_value(&quote(name), &one_of(Self::NAMES)))
    }
}

/// The message for a value of the wrong type or outside of what a field
/// takes. It ends up in front of the people who wrote the document, so
/// `expected` describes the value in words, never by a Rust type.
#[cold]
#[inline(never)]
pub(crate) fn invalid_value(found: &str, expected: &str) -> String {
    format!("invalid value {found}, expected {expected}")
}

/// What a keyword takes, for messages: `one of "portrait", "landscape"`.
#[cold]
#[inline(never)]
pub(crate) fn one_of(names: &[&str]) -> String {
    format!("one of \"{}\"", names.join("\", \""))
}

pub(crate) fn from_slice<T: ReadJson>(input: &[u8]) -> Result<T, ReadError> {
    let mut reader = Reader::new(input);
    let value = reader.read()?;
    reader.finish()?;
    Ok(value)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PathLead {
    Field,
    Index,
}

#[derive(Debug)]
pub(crate) struct ReadError {
    message: String,
    /// Where the JSON itself is broken. An invalid value has a path instead.
    syntax: Option<usize>,
    path: String,
    path_lead: Option<PathLead>,
    skip_index: bool,
}

impl ReadError {
    fn new(message: String) -> Self {
        Self {
            message,
            syntax: None,
            path: String::new(),
            path_lead: None,
            skip_index: false,
        }
    }

    #[cold]
    #[inline(never)]
    fn syntax(message: &str, offset: usize) -> Self {
        Self {
            syntax: Some(offset),
            ..Self::new(message.into())
        }
    }

    #[cold]
    fn recursion_limit(position: usize) -> Self {
        Self::syntax("recursion limit exceeded", position + 1)
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn field(self, field: &str) -> Self {
        self.prepend(field, PathLead::Field)
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn index(self, index: usize) -> Self {
        self.prepend(&format!("[{index}]"), PathLead::Index)
    }

    fn prepend(mut self, segment: &str, lead: PathLead) -> Self {
        if std::mem::take(&mut self.skip_index) && lead == PathLead::Index {
            return self;
        }
        if self.syntax.is_none() {
            let separator = if matches!(self.path_lead, Some(PathLead::Field)) {
                "."
            } else {
                ""
            };
            self.path = format!("{segment}{separator}{}", self.path);
            self.path_lead = Some(lead);
        }
        self
    }
    /// The legacy buffered sum types report payload errors at the aggregate.
    pub(crate) fn at_aggregate(mut self, list: bool) -> Self {
        self.path.clear();
        self.path_lead = None;
        self.skip_index = list;
        self
    }

    pub(crate) fn path(&self) -> Option<&str> {
        (!self.path.is_empty()).then_some(self.path.as_str())
    }

    /// The message, for broken JSON with the line and column in `input`.
    pub(crate) fn message(&self, input: &[u8]) -> String {
        let Some(offset) = self.syntax else {
            return self.message.clone();
        };
        let prefix = &input[..offset.min(input.len())];
        let line = 1 + prefix.iter().filter(|&&byte| byte == b'\n').count();
        let column = prefix
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(prefix.len(), |newline| prefix.len() - newline - 1);
        format!("{} at line {line} column {column}", self.message)
    }
}

pub(crate) struct StructMember<'a> {
    name: Cow<'a, str>,
    index: Option<usize>,
}

impl StructMember<'_> {
    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn locate(&self, error: ReadError) -> ReadError {
        match self.index {
            Some(index) => error.index(index),
            None => error.field(&self.name),
        }
    }
}
/// A source cursor. An enclosing object or array owns the separator state
/// while its callback reads members. Scalars are consumed one at a time.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a> {
    input: &'a [u8],
    // Validate the source once so unescaped strings can borrow text directly.
    // Keep scanning invalid input to report its original wire coordinates.
    utf8: Option<&'a str>,
    offset: usize,
    /// Where members that nobody reads have their values.
    ignored: [usize; 3],
    depth: u8,
    first: bool,
    object_tail: bool,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(input: &'a [u8]) -> Self {
        Self {
            input,
            utf8: std::str::from_utf8(input).ok(),
            offset: 0,
            ignored: [0; 3],
            depth: 0,
            first: true,
            object_tail: false,
        }
    }

    pub(crate) fn read<T: ReadJson>(&mut self) -> Result<T, ReadError> {
        T::read(self)
    }

    pub(crate) fn position(&self) -> usize {
        self.offset
            + self.input[self.offset..]
                .iter()
                .take_while(|&&byte| matches!(byte, b' ' | b'\n' | b'\r' | b'\t'))
                .count()
    }

    fn skip_ws(&mut self) {
        while matches!(
            self.input.get(self.offset),
            Some(b' ' | b'\n' | b'\r' | b'\t')
        ) {
            self.offset += 1;
        }
    }

    pub(crate) fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.input.get(self.offset).copied()
    }

    pub(crate) fn finish(&mut self) -> Result<(), ReadError> {
        if self.peek().is_none() {
            Ok(())
        } else {
            Err(self.syntax_here("trailing characters"))
        }
    }

    pub(crate) fn error(&self, message: impl Into<String>) -> ReadError {
        ReadError::new(message.into())
    }

    #[cold]
    #[inline(never)]
    fn syntax(&self, message: &'static str) -> ReadError {
        self.raw_diagnostic()
            .unwrap_or_else(|| self.syntax_here(message))
    }

    #[cold]
    #[inline(never)]
    fn raw_diagnostic(&self) -> Option<ReadError> {
        // A structural mismatch may follow an earlier syntax error. On the
        // error path, scan the full input with the same raw JSON grammar used
        // for version negotiation to recover the first syntax error.
        let mut probe = Self::new(self.input);
        probe
            .raw_value::<false>()
            .and_then(|()| probe.finish())
            .err()
    }

    #[cold]
    #[inline(never)]
    fn syntax_here(&self, message: &'static str) -> ReadError {
        let offset = (self.position() + 1).min(self.input.len());
        ReadError::syntax(message, offset)
    }

    /// The error for a next value that is not what the field takes.
    #[cold]
    #[inline(never)]
    pub(crate) fn expected(&self, expected: &str) -> ReadError {
        let mut probe = *self;
        match probe.found() {
            Ok(found) => self.error(invalid_value(&found, expected)),
            Err(error) => error,
        }
    }

    /// The next value for messages: scalars as written, `{…}` or `[…]`.
    fn found(&mut self) -> Result<Cow<'static, str>, ReadError> {
        let found = match self.peek() {
            Some(b'{') => "{…}",
            Some(b'[') => "[…]",
            Some(b'"') => return Ok(Cow::Owned(quote(&self.string()?))),
            Some(b't' | b'f') => {
                if self.boolean()? {
                    "true"
                } else {
                    "false"
                }
            }
            Some(b'n') => {
                self.literal(b"null")?;
                "null"
            }
            Some(b'-' | b'0'..=b'9') => return Ok(Cow::Owned(self.number()?.text())),
            None => return Err(self.syntax("EOF while parsing a value")),
            Some(_) => return Err(self.syntax("expected value")),
        };
        self.end_scalar()?;
        Ok(Cow::Borrowed(found))
    }

    /// Named and positional structs share the member loop and call the
    /// type-specific conversion only for a supplied field.
    #[inline(never)]
    pub(crate) fn structure(
        &mut self,
        names: &'static [&'static str],
        read: &mut dyn FnMut(&mut Self, StructMember<'a>) -> Result<(), ReadError>,
    ) -> Result<(), ReadError> {
        let (open, close) = if self.object_tail {
            (b'{', b'}')
        } else {
            match self.peek() {
                Some(b'{') => (b'{', b'}'),
                Some(b'[') => (b'[', b']'),
                _ => return Err(self.expected("an object")),
            }
        };
        self.container(open, close, |reader| {
            let mut index = 0;
            loop {
                let member = if open == b'{' {
                    let Some(name) = reader.next_field()? else {
                        break;
                    };
                    StructMember { name, index: None }
                } else {
                    if !reader.next_item()? {
                        break;
                    }
                    let Some(&name) = names.get(index) else {
                        return Err(reader
                            .error(format!("too many values, expected at most {}", names.len())));
                    };
                    let member = StructMember {
                        name: Cow::Borrowed(name),
                        index: Some(index),
                    };
                    index += 1;
                    member
                };
                read(reader, member)?;
            }
            Ok(())
        })
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn duplicate_field(&self, field: &str) -> ReadError {
        self.error(format!("duplicate field `{field}`"))
            .field(field)
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn unknown_field(&self, field: &str, names: &[&str]) -> ReadError {
        self.error(format!(
            "unknown field `{field}`, expected one of {}",
            names.join(", ")
        ))
        .field(field)
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn missing_field(&self, field: &str) -> ReadError {
        self.error(format!("missing field `{field}`"))
    }
    pub(crate) fn object<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        self.container(b'{', b'}', read)
    }

    pub(crate) fn array<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        self.container(b'[', b']', read)
    }

    pub(crate) fn open_object(&self) -> Result<Self, ReadError> {
        let mut probe = *self;
        probe.enter(b'{')?;
        Ok(probe)
    }

    /// Decode the struct payload from a cursor that already read its tag.
    pub(crate) fn continue_object<T>(
        &mut self,
        mut probe: Self,
        read: impl FnOnce(&mut Self) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        probe.object_tail = true;
        let value = read(&mut probe)?;
        debug_assert!(!probe.object_tail);
        self.offset = probe.offset;
        Ok(value)
    }

    fn container<T>(
        &mut self,
        open: u8,
        close: u8,
        read: impl FnOnce(&mut Self) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        let first = self.first;
        if !std::mem::take(&mut self.object_tail) {
            self.enter(open)?;
        }
        let value = read(self);
        self.depth -= 1;
        self.first = first;
        let value = value?;
        if self.peek() != Some(close) {
            return Err(self.syntax("expected end of container"));
        }
        self.offset += 1;
        Ok(value)
    }

    fn enter(&mut self, open: u8) -> Result<(), ReadError> {
        self.skip_ws();
        let position = self.offset;
        if self.input.get(position) != Some(&open) {
            return Err(self.expected(if open == b'{' { "an object" } else { "a list" }));
        }
        if self.depth == MAX_CONTAINERS {
            return Err(ReadError::recursion_limit(position));
        }
        self.offset = position + 1;
        self.depth += 1;
        self.first = true;
        Ok(())
    }

    fn member(&mut self, close: u8) -> Result<bool, ReadError> {
        self.next_member(close)
            .map_err(|error| self.raw_diagnostic().unwrap_or(error))
    }

    fn next_member(&mut self, close: u8) -> Result<bool, ReadError> {
        self.skip_ws();
        match self.input.get(self.offset) {
            None => return Err(self.syntax_here(container_eof(close))),
            Some(&byte) if byte == close => return Ok(false),
            Some(_) if self.first => self.first = false,
            Some(b',') => {
                self.offset += 1;
                self.skip_ws();
                match self.input.get(self.offset) {
                    None => return Err(self.syntax_here("EOF while parsing a value")),
                    Some(&byte) if byte == close => {
                        return Err(self.syntax_here("trailing comma"));
                    }
                    _ => {}
                }
            }
            Some(_) => return Err(self.syntax_here(container_separator(close))),
        }
        Ok(true)
    }

    pub(crate) fn next_field(&mut self) -> Result<Option<Cow<'a, str>>, ReadError> {
        while self.member(b'}')? {
            if self.input.get(self.offset) != Some(&b'"') {
                return Err(self.syntax("key must be a string"));
            }
            let key = self.string()?;
            self.colon()
                .map_err(|error| self.raw_diagnostic().unwrap_or(error))?;
            if self.ignored[0] == 0 || !self.ignored.contains(&self.position()) {
                return Ok(Some(key));
            }
            self.skip()?;
        }
        Ok(None)
    }

    fn key(&mut self) -> Result<Cow<'a, str>, ReadError> {
        if self.peek() != Some(b'"') {
            return Err(self.syntax_here("key must be a string"));
        }
        self.string()
    }

    fn colon(&mut self) -> Result<(), ReadError> {
        match self.peek() {
            Some(b':') => {
                self.offset += 1;
                Ok(())
            }
            Some(_) => Err(self.syntax_here("expected `:`")),
            None => Err(self.syntax_here("EOF while parsing an object")),
        }
    }

    pub(crate) fn next_item(&mut self) -> Result<bool, ReadError> {
        while self.member(b']')? {
            if self.ignored[0] == 0 || !self.ignored.contains(&self.offset) {
                return Ok(true);
            }
            self.skip()?;
        }
        Ok(false)
    }

    /// Reads without the members whose values start at `positions`; 0 stands
    /// for none.
    pub(crate) fn without<T>(
        &mut self,
        positions: [usize; 3],
        read: impl FnOnce(&mut Self) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        let previous = std::mem::replace(&mut self.ignored, positions);
        let value = read(self);
        self.ignored = previous;
        value
    }

    pub(crate) fn null(&mut self) -> Result<(), ReadError> {
        if self.peek() != Some(b'n') {
            return Err(self.expected("null"));
        }
        self.literal(b"null")?;
        self.end_scalar()
    }

    fn boolean(&mut self) -> Result<bool, ReadError> {
        match self.peek() {
            Some(b't') => self.literal(b"true").map(|()| true),
            Some(b'f') => self.literal(b"false").map(|()| false),
            _ => Err(self.expected("a boolean")),
        }
    }

    fn literal(&mut self, token: &[u8]) -> Result<(), ReadError> {
        self.skip_ws();
        for &expected in token {
            match self.input.get(self.offset) {
                None => return Err(self.syntax_here("EOF while parsing a value")),
                Some(&actual) if expected != actual => {
                    return Err(ReadError::syntax("expected ident", self.offset + 1));
                }
                Some(_) => self.offset += 1,
            }
        }
        Ok(())
    }

    /// Scalar tokens must end at a boundary even when a caller reads only
    /// part of a document. Strings and containers end at their delimiter.
    fn end_scalar(&self) -> Result<(), ReadError> {
        match self.input.get(self.offset) {
            None
            | Some(b' ' | b'\n' | b'\r' | b'\t' | b'"' | b'[' | b']' | b'{' | b'}' | b',' | b':') => {
                Ok(())
            }
            Some(_) => Err(self.syntax_here("trailing characters")),
        }
    }
}

fn container_eof(close: u8) -> &'static str {
    if close == b']' {
        "EOF while parsing a list"
    } else {
        "EOF while parsing an object"
    }
}

fn container_separator(close: u8) -> &'static str {
    if close == b']' {
        "expected `,` or `]`"
    } else {
        "expected `,` or `}`"
    }
}

impl ReadJson for bool {
    #[inline(never)]
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        let value = reader.boolean()?;
        reader.end_scalar()?;
        Ok(value)
    }
}

impl ReadJson for String {
    #[inline(never)]
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        reader.string().map(Cow::into_owned)
    }
}

impl<T: ReadJson> ReadJson for Vec<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        reader.array(|reader| {
            let mut values = Vec::new();
            while reader.next_item()? {
                let value = reader.read().map_err(|error| error.index(values.len()))?;
                values.push(value);
            }
            Ok(values)
        })
    }
}

impl<T: ReadJson> ReadJson for Option<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        if reader.peek() == Some(b'n') {
            reader.null()?;
            Ok(None)
        } else {
            reader.read().map(Some)
        }
    }
}

impl<T: ReadJson> ReadJson for Box<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        reader.read().map(Box::new)
    }
}

pub(crate) fn read_keyword<T: Keyword>(reader: &mut Reader<'_>) -> Result<T, ReadError> {
    if reader.peek() == Some(b'{') {
        return reader.object(|reader| {
            let key = reader
                .next_field()?
                .ok_or_else(|| reader.error(invalid_value("{}", &one_of(T::NAMES))))?;
            let value =
                T::from_keyword(&key).map_err(|message| reader.error(message).field(&key))?;
            reader.null().map_err(|error| error.field(&key))?;
            if reader.next_field()?.is_some() {
                return Err(reader.error("expected an object with a single key"));
            }
            Ok(value)
        });
    }
    read_name(reader)
}

/// A keyword as a string.
pub(crate) fn read_name<T: Keyword>(reader: &mut Reader<'_>) -> Result<T, ReadError> {
    if reader.peek() != Some(b'"') {
        return Err(reader.expected(&one_of(T::NAMES)));
    }
    let name = reader.string()?;
    T::from_keyword(&name).map_err(|message| reader.error(message))
}

/// Named fields in wire order, with their IR defaults and null policies.
/// Positional lists came from the original derived struct decoder.
macro_rules! wire_struct {
    ($type:ident { $($field:ident : $name:literal => $mode:ident),* $(,)? }) => {
        impl $crate::decode::wire::ReadJson for $type {
            fn read(
                reader: &mut $crate::decode::wire::Reader<'_>,
            ) -> Result<Self, $crate::decode::wire::ReadError> {
                const FIELDS: &[&str] = &[$($name),*];
                $(let mut $field = None;)*
                reader.structure(FIELDS, &mut |reader, member| {
                    match member.name() {
                        $($name => {
                            if $field.is_some() {
                                return Err(reader.duplicate_field($name));
                            }
                            $field = Some($crate::decode::wire::wire_field!(reader, $mode)
                                .map_err(|error| member.locate(error))?);
                        })*
                        name => return Err(reader.unknown_field(name, FIELDS)),
                    }
                    Ok(())
                })?;
                Ok(Self {
                    $($field: $crate::decode::wire::wire_default!(reader, $field, $name, $mode)),*
                })
            }
        }

        #[cfg(feature = "typescript")]
        impl $crate::typescript::TypeScript for $type {
            fn reference() -> String {
                stringify!($type).to_owned()
            }
        }

        #[cfg(feature = "typescript")]
        impl $crate::typescript::Object for $type {
            fn members() -> Result<String, String> {
                let mut members = String::new();
                $($crate::typescript::member(
                    &mut members,
                    (stringify!($type), stringify!($field)),
                    $name,
                    stringify!($mode) != "required",
                    |value: &Self| &value.$field,
                )?;)*
                Ok(members)
            }
        }

        #[cfg(feature = "typescript")]
        impl $crate::typescript::Declaration for $type {
            fn declaration() -> Result<String, String> {
                $crate::typescript::object::<Self>(stringify!($type))
            }
        }
    };
}
macro_rules! wire_field {
    ($reader:ident, optional) => {
        if $reader.peek() == Some(b'n') {
            $reader.null().and_then(|()| {
                Err($reader.error("omit the optional field instead of passing null"))
            })
        } else {
            $reader.read()
        }
    };
    ($reader:ident, $mode:ident) => {
        $reader.read()
    };
}

macro_rules! wire_default {
    ($reader:ident, $field:ident, $name:literal, required) => {
        $field.ok_or_else(|| $reader.missing_field($name))?
    };
    ($reader:ident, $field:ident, $name:literal, $mode:ident) => {
        $field.unwrap_or_default()
    };
}

macro_rules! wire_keyword {
    ($type:ident { $($name:literal => $variant:ident),+ $(,)? }) => {
        impl $crate::decode::wire::Keyword for $type {
            const NAMES: &'static [&'static str] = &[$($name),+];

            fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }

        impl $crate::decode::wire::ReadJson for $type {
            fn read(
                reader: &mut $crate::decode::wire::Reader<'_>,
            ) -> Result<Self, $crate::decode::wire::ReadError> {
                $crate::decode::wire::read_keyword(reader)
            }
        }

        #[cfg(feature = "typescript")]
        impl $crate::typescript::TypeScript for $type {
            fn reference() -> String {
                stringify!($type).to_owned()
            }
        }

        #[cfg(feature = "typescript")]
        impl $crate::typescript::Declaration for $type {
            fn declaration() -> Result<String, String> {
                // Every variant needs a keyword.
                const _: fn(&$type) = |value| match value {
                    $($type::$variant)|+ => {}
                };
                Ok($crate::typescript::keywords(stringify!($type), &[$($name),+]))
            }
        }
    };
}

pub(crate) use {wire_default, wire_field, wire_keyword, wire_struct};
