//! Conversions between Rust and JavaScript values, and the errors of the
//! binding.

use std::ffi::CStr;

pub(super) use super::bytes::ByteView;
pub(super) use super::scope::{Args, Callback, Env, Field, Function, Value};

use super::raw;

#[derive(Debug)]
pub(super) enum Error {
    Api(raw::Status),
    Argument(&'static str),
    Internal(&'static str),
    Engine(crate::Error),
}

pub(super) type Result<T> = std::result::Result<T, Error>;

pub(super) fn check(status: raw::Status) -> Result<()> {
    if status == raw::OK {
        Ok(())
    } else {
        Err(Error::Api(status))
    }
}

// Node-API status codes are contiguous. Keep the Error.code strings exposed
// by the previous binding, in addition to the structured engine payload.
fn status_name(status: raw::Status) -> &'static str {
    const NAMES: &[&str] = &[
        "Ok",
        "InvalidArg",
        "ObjectExpected",
        "StringExpected",
        "NameExpected",
        "FunctionExpected",
        "NumberExpected",
        "BooleanExpected",
        "ArrayExpected",
        "GenericFailure",
        "PendingException",
        "Cancelled",
        "EscapeCalledTwice",
        "HandleScopeMismatch",
        "CallbackScopeMismatch",
        "QueueFull",
        "Closing",
        "BigintExpected",
        "DateExpected",
        "ArrayBufferExpected",
        "DetachableArraybufferExpected",
        "WouldDeadlock",
        "NoExternalBuffersAllowed",
    ];
    usize::try_from(status)
        .ok()
        .and_then(|index| NAMES.get(index))
        .copied()
        .unwrap_or("Unknown")
}

impl From<crate::Error> for Error {
    fn from(error: crate::Error) -> Self {
        Self::Engine(error)
    }
}

impl Error {
    pub(super) fn internal(message: &'static str) -> Self {
        Self::Internal(message)
    }

    pub(super) fn into_value<'js>(self, env: &Env<'js>) -> Result<Value<'js>> {
        match self {
            Self::Api(raw::PENDING_EXCEPTION) => env.clear_exception(),
            Self::Api(status) => {
                env.error_with(status_name(status), &format!("Node-API error {status}"))
            }
            Self::Argument(message) => env.error_with("InvalidArg", message),
            Self::Internal(message) => env.error(message),
            Self::Engine(error) => super::js_error(env, &error),
        }
    }
}

impl<'js> Env<'js> {
    pub(super) fn error(&self, text: &str) -> Result<Value<'js>> {
        self.error_with("GenericFailure", text)
    }

    fn error_with(&self, code: &str, text: &str) -> Result<Value<'js>> {
        let error = self.error_object(self.string(text)?)?;
        self.set(error, c"code", self.string(code)?)?;
        Ok(error)
    }

    /// Throws `error`, unless it is an exception that is already pending.
    pub(super) fn throw(&self, error: Error) {
        if matches!(error, Error::Api(raw::PENDING_EXCEPTION)) {
            return;
        }
        // If throwing fails, an exception is pending, and Node keeps it.
        let _ = match error.into_value(self) {
            Ok(error) => self.throw_value(error),
            Err(_) => self.throw_message(c"RentnerPDF Node-API error"),
        };
    }

    /// A `Buffer` with a copy of `bytes`, which are freed at once.
    pub(super) fn buffer(&self, bytes: Vec<u8>) -> Result<Value<'js>> {
        self.buffer_copy(&bytes)
    }

    pub(super) fn optional(&self, value: Option<Value<'js>>) -> Result<Option<Value<'js>>> {
        match value {
            Some(value) if !matches!(self.value_type(value)?, raw::NULL | raw::UNDEFINED) => {
                Ok(Some(value))
            }
            _ => Ok(None),
        }
    }

    pub(super) fn set(
        &self,
        object: Value<'js>,
        name: &'static CStr,
        value: Value<'js>,
    ) -> Result<()> {
        self.define(object, &[Field::named(name, value)])
    }

    pub(super) fn object_with(&self, fields: &[Field<'js>]) -> Result<Value<'js>> {
        let object = self.object()?;
        self.define(object, fields)?;
        Ok(object)
    }

    pub(super) fn string_key(&self, key: &str, value: &str) -> Result<Field<'js>> {
        Ok(Field::keyed(self.string(key)?, self.string(value)?))
    }

    pub(super) fn object_with_optional<const N: usize>(
        &self,
        fields: [Option<Field<'js>>; N],
    ) -> Result<Value<'js>> {
        let object = self.object()?;
        let mut subset: [_; N] = std::array::from_fn(|_| Field::named(c"", object));
        let mut count = 0;
        for field in fields.into_iter().flatten() {
            subset[count] = field;
            count += 1;
        }
        self.define(object, &subset[..count])?;
        Ok(object)
    }

    pub(super) fn read_array<T>(
        &self,
        value: Value<'js>,
        mut read: impl FnMut(Value<'js>) -> Result<T>,
    ) -> Result<Vec<T>> {
        if !self.is_array(value)? {
            return Err(Error::Argument("expected an array"));
        }
        let mut values = Vec::new();
        for index in 0..self.array_length(value)? {
            values.push(read(self.element(value, index)?)?);
        }
        Ok(values)
    }

    pub(super) fn array<T>(
        &self,
        items: impl ExactSizeIterator<Item = T>,
        mut write: impl FnMut(T) -> Result<Value<'js>>,
    ) -> Result<Value<'js>> {
        let array = self.array_of_length(items.len())?;
        for (index, item) in items.enumerate() {
            let index =
                u32::try_from(index).map_err(|_| Error::internal("array index overflow"))?;
            self.set_element(array, index, write(item)?)?;
        }
        Ok(array)
    }

    pub(super) fn read_string(&self, value: Value<'js>) -> Result<String> {
        let capacity = self
            .string_bytes(value, &mut [])?
            .checked_add(1)
            .ok_or_else(|| Error::internal("string length overflow"))?;
        let mut text = vec![0_u8; capacity];
        let length = self.string_bytes(value, &mut text)?;
        text.truncate(length);
        String::from_utf8(text).map_err(|_| Error::internal("Node-API returned invalid UTF-8"))
    }

    /// `value` if it is a function, else the argument error `message`.
    pub(super) fn require_function(
        &self,
        value: Value<'js>,
        message: &'static str,
    ) -> Result<Value<'js>> {
        if self.value_type(value)? == raw::FUNCTION {
            Ok(value)
        } else {
            Err(Error::Argument(message))
        }
    }

    /// Calls `function` with `this` undefined. A thrown exception is
    /// cleared and reported as [`Error::Api`] with the pending status.
    pub(super) fn call(&self, function: Value<'js>, args: &[Value<'js>]) -> Result<()> {
        let result = self.call_function(self.undefined()?, function, args);
        if matches!(result, Err(Error::Api(raw::PENDING_EXCEPTION))) {
            let _ = self.clear_exception();
        }
        result.map(|_| ())
    }
}
