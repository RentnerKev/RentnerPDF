//! A cursor over big-endian font data with the semantics of read-fonts'
//! `Cursor`: every read advances by the size of its value, also when the
//! value does not fit, so a failed read leaves no bytes to read.

use super::Error;
use crate::fonts::sfnt::read::{Scalar, read};

#[derive(Clone)]
pub(crate) struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// Reads a scalar and advances past it.
    pub(crate) fn read<T: Scalar>(&mut self) -> Result<T, Error> {
        let value = read(self.data, self.pos).ok_or(Error::OutOfBounds);
        self.pos = self.pos.saturating_add(T::SIZE);
        value
    }

    /// Reads `len` bytes and advances past them.
    pub(crate) fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let end = self.pos.checked_add(len).ok_or(Error::OutOfBounds)?;
        let bytes = self.data.get(self.pos..end).ok_or(Error::OutOfBounds);
        self.pos = self.pos.saturating_add(len);
        bytes
    }

    pub(crate) fn advance_by(&mut self, len: usize) {
        self.pos = self.pos.saturating_add(len);
    }

    /// The position, if it lies within the data or at its end.
    pub(crate) fn position(&self) -> Option<usize> {
        (self.pos <= self.data.len()).then_some(self.pos)
    }

    pub(crate) fn remaining_bytes(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
}
