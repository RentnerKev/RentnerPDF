//! The `maxp` table: the number of glyphs and the font's maxima.

use super::ReadError;
use super::read::field;

/// The `maxp` table.
#[derive(Clone, Copy)]
pub struct Maxp<'a>(&'a [u8]);

impl<'a> Maxp<'a> {
    /// The size of version 0.5, which CFF fonts use.
    const SIZE: usize = 6;

    pub(super) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    /// The version as a 16.16 number: 0x00005000 or 0x00010000.
    pub fn version(&self) -> u32 {
        field(self.0, 0)
    }

    /// The number of glyphs in the font.
    pub fn num_glyphs(&self) -> u16 {
        field(self.0, 4)
    }
}
