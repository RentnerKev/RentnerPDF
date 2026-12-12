//! The `hhea` table: the header of the horizontal metrics.

use super::ReadError;
use super::read::field;

/// The `hhea` table.
#[derive(Clone, Copy)]
pub struct Hhea<'a>(&'a [u8]);

impl<'a> Hhea<'a> {
    /// The size of version 1.0.
    const SIZE: usize = 36;

    pub(super) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    /// The typographic ascent of Apple platforms.
    pub fn ascender(&self) -> i16 {
        field(self.0, 4)
    }

    /// The typographic descent of Apple platforms, usually negative.
    pub fn descender(&self) -> i16 {
        field(self.0, 6)
    }

    /// The typographic line gap of Apple platforms.
    pub fn line_gap(&self) -> i16 {
        field(self.0, 8)
    }

    /// The maximum advance width in `hmtx`.
    pub fn advance_width_max(&self) -> u16 {
        field(self.0, 10)
    }

    /// The rise of the caret slope: 1 for vertical text, with a run of 0.
    pub fn caret_slope_rise(&self) -> i16 {
        field(self.0, 18)
    }

    /// The run of the caret slope.
    pub fn caret_slope_run(&self) -> i16 {
        field(self.0, 20)
    }

    /// The number of advance widths and side bearings in `hmtx`.
    pub fn number_of_h_metrics(&self) -> u16 {
        field(self.0, 34)
    }
}
