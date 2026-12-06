//! The IR's typed JSON input. Serde JSON still reads the individual JSON
//! tokens and supplies syntax diagnostics. The cursor preserves source order
//! and duplicate members so the IR converters can validate them at the field.

use std::borrow::Cow;

use serde_json::value::RawValue;

// Match the existing serde_json limit, including the root container.
const MAX_CONTAINERS: u8 = 127;

pub(crate) trait ReadJson: Sized {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError>;
}

pub(crate) trait Keyword: Sized {
    fn from_keyword(name: &str) -> Result<Self, String>;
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
    offset: usize,
    syntax: bool,
    path: String,
    path_lead: Option<PathLead>,
    skip_next: Option<PathLead>,
}

impl ReadError {
    fn new(message: String, offset: usize, syntax: bool) -> Self {
        Self {
            message,
            offset,
            syntax,
            path: String::new(),
            path_lead: None,
            skip_next: None,
        }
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
        if self.skip_next.take() == Some(lead) {
            return self;
        }
        if !self.syntax {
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
    pub(crate) fn at_aggregate(mut self, offset: usize, list: bool) -> Self {
        self.offset = offset;
        self.path.clear();
        self.path_lead = None;
        self.skip_next = list.then_some(PathLead::Index);
        self
    }

    pub(super) fn path(&self) -> Option<&str> {
        (!self.path.is_empty()).then_some(self.path.as_str())
    }

    pub(crate) fn message(&self, input: &[u8]) -> String {
        let prefix = &input[..self.offset.min(input.len())];
        let line = 1 + prefix.iter().filter(|&&byte| byte == b'\n').count();
        let column = prefix
            .iter()
            .rposition(|&byte| byte == b'\n')
            .map_or(prefix.len(), |newline| prefix.len() - newline - 1);
        format!("{} at line {line} column {column}", self.message)
    }
}

// Instantiate the existing reader only for concrete lexer types.
macro_rules! json_token {
    ($reader:ident, $type:ty) => {
        $reader.token(|input| {
            let mut tokens = serde_json::Deserializer::from_slice(input).into_iter::<$type>();
            (tokens.next(), tokens.byte_offset())
        })
    };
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
    offset: usize,
    depth: u8,
    first: bool,
    ignored: Option<usize>,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(input: &'a [u8]) -> Self {
        Self {
            input,
            offset: 0,
            depth: 0,
            first: true,
            ignored: None,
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

    pub(crate) fn peek(&self) -> Option<u8> {
        self.input.get(self.position()).copied()
    }

    pub(crate) fn finish(&mut self) -> Result<(), ReadError> {
        if self.peek().is_none() {
            Ok(())
        } else {
            Err(self.syntax("trailing characters"))
        }
    }

    pub(crate) fn error(&self, message: impl Into<String>) -> ReadError {
        ReadError::new(message.into(), self.offset, false)
    }

    /// A custom validation error after a complete value uses the position of
    /// the closing delimiter when the value was the last member.
    #[cold]
    #[inline(never)]
    pub(crate) fn value_error(&self, message: impl Into<String>) -> ReadError {
        let mut error = self.error(message);
        error.skip_next = match self.peek() {
            Some(b'}') => Some(PathLead::Field),
            Some(b']') => Some(PathLead::Index),
            _ => None,
        };
        if error.skip_next.is_some() {
            error.offset = self.position() + 1;
        }
        error
    }
    #[cold]
    #[inline(never)]
    fn syntax(&self, message: &'static str) -> ReadError {
        // Use the JSON reader's diagnostics when it recognizes the failure.
        if let Err(error) = serde_json::from_slice::<&RawValue>(self.input) {
            return json_error(self.input, 0, error);
        }
        let offset = (self.position() + 1).min(self.input.len());
        ReadError::new(message.into(), offset, true)
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn expected(&self, expected: &str) -> ReadError {
        let start = self.position();
        let mut probe = *self;
        let actual = match self.peek() {
            Some(b'{') => "map",
            Some(b'[') => "sequence",
            Some(b'"') => match probe.string() {
                Ok(_) => "string",
                Err(error) => return error,
            },
            Some(b't' | b'f') => match probe.read::<bool>() {
                Ok(_) => "boolean",
                Err(error) => return error,
            },
            Some(b'n') => match probe.null() {
                Ok(()) => "null",
                Err(error) => return error,
            },
            Some(b'-' | b'0'..=b'9') => match json_token!(probe, serde_json::Number) {
                Ok(number) if number.is_f64() => "floating point",
                Ok(_) => "integer",
                Err(error) => return error,
            },
            _ => return self.syntax("expected value"),
        };
        ReadError::new(
            format!("invalid type: {actual}, expected {expected}"),
            probe.offset.max(start + 1),
            false,
        )
    }
    /// Named and positional structs share the member loop and call the
    /// type-specific conversion only for a supplied field.
    #[inline(never)]
    pub(crate) fn structure(
        &mut self,
        names: &'static [&'static str],
        type_name: &'static str,
        read: &mut dyn FnMut(&mut Self, StructMember<'a>) -> Result<(), ReadError>,
    ) -> Result<(), ReadError> {
        let (open, close) = match self.peek() {
            Some(b'{') => (b'{', b'}'),
            Some(b'[') => (b'[', b']'),
            _ => return Err(self.expected(&format!("struct {type_name}"))),
        };
        self.container(open, close, "a struct", |reader| {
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
                        return Err(reader.error(format!(
                            "invalid length {}, expected struct {type_name}",
                            index + 1
                        )));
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
        self.container(b'{', b'}', "a map", read)
    }

    pub(crate) fn array<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        self.container(b'[', b']', "a sequence", read)
    }

    pub(crate) fn scan_object<T>(
        &self,
        scan: impl FnOnce(&mut Self) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        let mut probe = *self;
        probe.enter(b'{', "a map")?;
        scan(&mut probe)
    }

    fn container<T>(
        &mut self,
        open: u8,
        close: u8,
        expected: &str,
        read: impl FnOnce(&mut Self) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        let first = self.first;
        self.enter(open, expected)?;
        let value = read(self);
        self.depth -= 1;
        self.first = first;
        let value = value?;
        if self.peek() != Some(close) {
            return Err(self.syntax("expected end of container"));
        }
        self.offset = self.position() + 1;
        Ok(value)
    }

    fn enter(&mut self, open: u8, expected: &str) -> Result<(), ReadError> {
        let position = self.position();
        if self.input.get(position) != Some(&open) {
            return Err(self.expected(expected));
        }
        if self.depth == MAX_CONTAINERS {
            return Err(ReadError::new(
                "recursion limit exceeded".into(),
                position + 1,
                true,
            ));
        }
        self.offset = position + 1;
        self.depth += 1;
        self.first = true;
        Ok(())
    }

    fn member(&mut self, close: u8) -> Result<bool, ReadError> {
        self.offset = self.position();
        if self.peek() == Some(close) {
            return Ok(false);
        }
        if !self.first {
            if self.peek() != Some(b',') {
                return Err(self.syntax("expected comma or end of container"));
            }
            self.offset += 1;
            self.offset = self.position();
            if self.peek() == Some(close) {
                return Err(self.syntax("trailing comma"));
            }
        }
        self.first = false;
        Ok(true)
    }

    pub(crate) fn next_field(&mut self) -> Result<Option<Cow<'a, str>>, ReadError> {
        while self.member(b'}')? {
            if self.peek() != Some(b'"') {
                return Err(self.syntax("key must be a string"));
            }
            let key = self.string()?;
            if self.peek() != Some(b':') {
                return Err(self.syntax("expected `:`"));
            }
            self.offset = self.position() + 1;
            if self.ignored != Some(self.position()) {
                return Ok(Some(key));
            }
            self.skip()?;
        }
        Ok(None)
    }

    pub(crate) fn next_item(&mut self) -> Result<bool, ReadError> {
        while self.member(b']')? {
            if self.ignored != Some(self.position()) {
                return Ok(true);
            }
            self.skip()?;
        }
        Ok(false)
    }

    pub(crate) fn without<T>(
        &mut self,
        position: usize,
        read: impl FnOnce(&mut Self) -> Result<T, ReadError>,
    ) -> Result<T, ReadError> {
        let previous = self.ignored.replace(position);
        let value = read(self);
        self.ignored = previous;
        value
    }

    pub(crate) fn null(&mut self) -> Result<(), ReadError> {
        json_token!(self, ())
    }

    pub(crate) fn skip(&mut self) -> Result<(), ReadError> {
        json_token!(self, &RawValue).map(|_| ())
    }

    /// Borrow ordinary keys and discriminator strings. The scalar parser also
    /// handles escaped keys, invalid UTF-8 and Unicode escapes.
    pub(crate) fn string(&mut self) -> Result<Cow<'a, str>, ReadError> {
        let position = self.position();
        if self.input.get(position) == Some(&b'"') {
            let start = position + 1;
            let rest = &self.input[start..];
            if let Some(end) = rest
                .iter()
                .position(|&byte| byte == b'"' || byte == b'\\' || byte < 0x20)
                && rest[end] == b'"'
                && let Ok(text) = std::str::from_utf8(&rest[..end])
            {
                self.offset = start + end + 1;
                return Ok(Cow::Borrowed(text));
            }
        }
        json_token!(self, String).map(Cow::Owned)
    }

    fn token<T>(
        &mut self,
        read: impl FnOnce(&'a [u8]) -> (Option<Result<T, serde_json::Error>>, usize),
    ) -> Result<T, ReadError> {
        let start = self.position();
        let (token, consumed) = read(&self.input[start..]);
        match token {
            Some(Ok(value)) => {
                self.offset = start + consumed;
                Ok(value)
            }
            Some(Err(error)) => Err(json_error(self.input, start, error)),
            None => Err(self.syntax("EOF while parsing a value")),
        }
    }

    pub(crate) fn buffered_value(&mut self) -> Result<serde_json::Value, ReadError> {
        let start = self.position();
        let value = json_token!(self, serde_json::Value)?;
        self.check_buffered_depth(start)?;
        Ok(value)
    }

    /// The JSON parser starts a fresh depth budget for the buffered token.
    /// Include the surrounding IR containers when checking its depth.
    fn check_buffered_depth(&self, start: usize) -> Result<(), ReadError> {
        let mut depth = self.depth;
        let mut string = false;
        let mut escaped = false;
        for (index, &byte) in self.input[start..self.offset].iter().enumerate() {
            if string {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'"' {
                    string = false;
                }
                continue;
            }
            match byte {
                b'"' => string = true,
                b'{' | b'[' => {
                    if depth == MAX_CONTAINERS {
                        return Err(ReadError::new(
                            "recursion limit exceeded".into(),
                            start + index + 1,
                            true,
                        ));
                    }
                    depth += 1;
                }
                b'}' | b']' => depth -= 1,
                _ => {}
            }
        }
        Ok(())
    }
}

#[cold]
#[inline(never)]
fn json_error(input: &[u8], start: usize, error: serde_json::Error) -> ReadError {
    let position = format!(" at line {} column {}", error.line(), error.column());
    let message = error.to_string();
    let message = message
        .strip_suffix(&position)
        .unwrap_or(&message)
        .to_owned();
    let offset = if error.line() <= 1 {
        start + error.column()
    } else {
        input[start..]
            .iter()
            .enumerate()
            .filter(|&(_, &byte)| byte == b'\n')
            .nth(error.line() - 2)
            .map_or(start, |(newline, _)| start + newline + 1 + error.column())
    };
    ReadError::new(message, offset, !error.is_data())
}

macro_rules! scalar {
    ($($type:ty),+ $(,)?) => {$(
        impl ReadJson for $type {
            #[inline(never)]
            fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
                json_token!(reader, $type)
            }
        }
    )+};
}

scalar!(bool, f32, f64, i32, i64, u8, u16, u32, u64, usize);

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
                .ok_or_else(|| reader.error("expected a variant"))?;
            let value =
                T::from_keyword(&key).map_err(|message| reader.error(message).field(&key))?;
            reader.null().map_err(|error| error.field(&key))?;
            if reader.next_field()?.is_some() {
                return Err(reader.error("expected a map with a single key"));
            }
            Ok(value)
        });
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
                reader.structure(FIELDS, stringify!($type), &mut |reader, member| {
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
    };
}
macro_rules! wire_field {
    ($reader:ident, optional) => {
        if $reader.peek() == Some(b'n') {
            $reader.null().and_then(|()| {
                Err($reader.value_error("omit the optional IR field instead of passing null"))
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
            fn from_keyword(name: &str) -> Result<Self, String> {
                match name {
                    $($name => Ok(Self::$variant),)+
                    _ => Err(format!(
                        "unknown variant `{name}`, expected one of {}",
                        [$(concat!("`", $name, "`")),+].join(", ")
                    )),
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
    };
}

pub(crate) use {wire_default, wire_field, wire_keyword, wire_struct};
