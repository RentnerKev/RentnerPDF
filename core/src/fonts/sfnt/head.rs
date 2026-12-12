//! The `head` table: global font information.

use super::ReadError;
use super::read::field;

/// The `head` table.
#[derive(Clone, Copy)]
pub struct Head<'a>(&'a [u8]);

impl<'a> Head<'a> {
    /// The size of version 1.0.
    const SIZE: usize = 54;

    pub(super) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    /// The value that makes the checksum of the font file 0xB1B0AFBA.
    pub fn checksum_adjustment(&self) -> u32 {
        field(self.0, 8)
    }

    /// The units per em, from 16 to 16384 in valid fonts.
    pub fn units_per_em(&self) -> u16 {
        field(self.0, 18)
    }

    /// The minimum x of all glyph bounding boxes.
    pub fn x_min(&self) -> i16 {
        field(self.0, 36)
    }

    /// The minimum y of all glyph bounding boxes.
    pub fn y_min(&self) -> i16 {
        field(self.0, 38)
    }

    /// The maximum x of all glyph bounding boxes.
    pub fn x_max(&self) -> i16 {
        field(self.0, 40)
    }

    /// The maximum y of all glyph bounding boxes.
    pub fn y_max(&self) -> i16 {
        field(self.0, 42)
    }

    /// The `macStyle` flags, reserved bits included: bit 0 bold, bit 1 italic.
    pub fn mac_style(&self) -> u16 {
        field(self.0, 44)
    }

    /// 0 for short and 1 for long offsets in `loca`.
    pub fn index_to_loc_format(&self) -> i16 {
        field(self.0, 50)
    }
}
