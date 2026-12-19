//! ABI metadata uses little-endian u32 and f64 scalars, a single 0 or 1
//! byte for booleans, a u32 byte length followed by UTF-8 bytes for strings,
//! a boolean followed by the value for options, and a u32 count followed by
//! the entries for lists. The PDF, when present, stays in a separate buffer.

use crate::{Error, ErrorCode, Warning};

pub(super) fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidDocument, message)
}

pub(super) fn allocation_failed() -> Error {
    Error::new(ErrorCode::Internal, "cannot allocate a WebAssembly buffer")
}

pub(super) struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let (bytes, rest) = self.0.split_at_checked(len).ok_or_else(truncated)?;
        self.0 = rest;
        Ok(bytes)
    }

    fn scalar<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (bytes, rest) = self.0.split_first_chunk().ok_or_else(truncated)?;
        self.0 = rest;
        Ok(*bytes)
    }

    pub(super) fn finish(self) -> Result<(), Error> {
        if !self.0.is_empty() {
            return Err(invalid("trailing WebAssembly request metadata"));
        }
        Ok(())
    }

    pub(super) fn bool(&mut self) -> Result<bool, Error> {
        match self.scalar::<1>()? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(invalid("invalid boolean in WebAssembly request metadata")),
        }
    }

    pub(super) fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.scalar()?))
    }

    pub(super) fn f64(&mut self) -> Result<f64, Error> {
        Ok(f64::from_le_bytes(self.scalar()?))
    }

    pub(super) fn str(&mut self) -> Result<&'a str, Error> {
        let len = self.u32()? as usize;
        std::str::from_utf8(self.take(len)?)
            .map_err(|_| invalid("invalid UTF-8 in WebAssembly request metadata"))
    }

    pub(super) fn string(&mut self) -> Result<String, Error> {
        let value = self.str()?;
        let mut string = String::new();
        string
            .try_reserve_exact(value.len())
            .map_err(|_| allocation_failed())?;
        string.push_str(value);
        Ok(string)
    }

    pub(super) fn option<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, Error>,
    ) -> Result<Option<T>, Error> {
        if self.bool()? {
            return read(self).map(Some);
        }
        Ok(None)
    }

    pub(super) fn list<T>(
        &mut self,
        min_entry_bytes: usize,
        mut read: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let count = self.list_len(min_entry_bytes)?;
        let mut values = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|_| allocation_failed())?;
        for _ in 0..count {
            values.push(read(self)?);
        }
        Ok(values)
    }

    pub(super) fn list_len(&mut self, min_entry_bytes: usize) -> Result<usize, Error> {
        let count = self.u32()? as usize;
        if count > self.0.len() / min_entry_bytes {
            return Err(truncated());
        }
        Ok(count)
    }
}

fn truncated() -> Error {
    invalid("truncated WebAssembly request metadata")
}

#[derive(Default)]
pub(super) struct Writer(Vec<u8>);

impl Writer {
    #[cfg(test)]
    pub(super) fn capacity(&self) -> usize {
        self.0.capacity()
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.0
            .try_reserve(bytes.len())
            .map_err(|_| allocation_failed())?;
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    pub(super) fn u32(&mut self, value: u32) -> Result<(), Error> {
        self.write(&value.to_le_bytes())
    }

    pub(super) fn f64(&mut self, value: f64) -> Result<(), Error> {
        self.write(&value.to_le_bytes())
    }

    pub(super) fn count(&mut self, len: usize) -> Result<(), Error> {
        self.u32(u32::try_from(len).map_err(|_| allocation_failed())?)
    }

    pub(super) fn str(&mut self, value: &str) -> Result<(), Error> {
        self.count(value.len())?;
        self.write(value.as_bytes())
    }

    pub(super) fn optional_str(&mut self, value: Option<&str>) -> Result<(), Error> {
        self.write(&[u8::from(value.is_some())])?;
        if let Some(value) = value {
            self.str(value)?;
        }
        Ok(())
    }

    pub(super) fn warnings(&mut self, warnings: &[Warning]) -> Result<(), Error> {
        self.count(warnings.len())?;
        for warning in warnings {
            self.str(warning.code().as_str())?;
            self.str(warning.message())?;
            self.optional_str(warning.path())?;
            self.optional_str(warning.class())?;
            self.optional_str(warning.suggestion())?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct ResultParts {
    pub(super) metadata: Writer,
    pub(super) pdf: Vec<u8>,
}

impl ResultParts {
    pub(super) fn clear(&mut self) {
        self.pdf = Vec::new();
        self.metadata.0.clear();
        if self.metadata.0.capacity() > super::WIRE_CACHE_BYTES {
            self.metadata = Writer::default();
        }
    }

    pub(super) fn part(&self, part: u32) -> &[u8] {
        match part {
            0 => &self.metadata.0,
            1 => &self.pdf,
            _ => &[],
        }
    }

    pub(super) fn error(&mut self, error: &Error) -> Result<(), Error> {
        self.clear();
        let out = &mut self.metadata;
        out.str(error.code().as_str())?;
        out.str(error.message())?;
        out.optional_str(error.path())?;
        out.str(&error.to_string())?;
        out.count(error.details().count())?;
        for (name, value) in error.details() {
            out.str(name)?;
            out.str(value)?;
        }
        Ok(())
    }
}
