//! Reads what the host passes as bytes. Numbers are 32-bit and little-endian,
//! and texts follow their length in bytes.

use super::Error;

/// What is left of the input.
pub(super) struct Input<'a>(pub(super) &'a [u8]);

impl<'a> Input<'a> {
    pub(super) fn chunk(&mut self) -> Result<[u8; 4], Error> {
        let (chunk, rest) = self.0.split_first_chunk().ok_or(Error::InvalidPdf)?;
        self.0 = rest;
        Ok(*chunk)
    }

    pub(super) fn word(&mut self) -> Result<usize, Error> {
        Ok(u32::from_le_bytes(self.chunk()?) as usize)
    }

    pub(super) fn number(&mut self) -> Result<f32, Error> {
        Ok(f32::from_le_bytes(self.chunk()?))
    }

    pub(super) fn bytes(&mut self) -> Result<&'a [u8], Error> {
        let length = self.word()?;
        let (value, rest) = self.0.split_at_checked(length).ok_or(Error::InvalidPdf)?;
        self.0 = rest;
        Ok(value)
    }

    pub(super) fn text(&mut self) -> Result<String, Error> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| Error::InvalidPdf)
    }

    /// Every item takes some of the input, which bounds a wrong `count`.
    pub(super) fn list<T>(
        &mut self,
        count: usize,
        mut item: impl FnMut(&mut Self) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        (0..count).map(|_| item(self)).collect()
    }
}
