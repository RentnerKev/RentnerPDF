//! The `OS/2` table: metrics and classification for Windows.

use super::ReadError;
use super::read::{field, read};

/// The `OS/2` table.
#[derive(Clone, Copy)]
pub struct Os2<'a>(&'a [u8]);

impl<'a> Os2<'a> {
    /// The size of version 0.
    const SIZE: usize = 78;

    /// `fsSelection`: italic or oblique glyphs.
    pub const ITALIC: u16 = 0x0001;
    /// `fsSelection`: the default bold weight of the family.
    pub const BOLD: u16 = 0x0020;
    /// `fsSelection`: glyphs drawn on a slant (version 4).
    pub const OBLIQUE: u16 = 0x0200;
    /// `fsSelection`: the typographic metrics give the line spacing.
    pub const USE_TYPO_METRICS: u16 = 0x0080;

    pub(super) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    /// The table version.
    pub fn version(&self) -> u16 {
        field(self.0, 0)
    }

    /// The average advance width of the lowercase Latin letters or all glyphs.
    pub fn x_avg_char_width(&self) -> i16 {
        field(self.0, 2)
    }

    /// The weight class, 1 to 1000; 400 is regular.
    pub fn us_weight_class(&self) -> u16 {
        field(self.0, 4)
    }

    /// The width class, 1 to 9; 5 is normal.
    pub fn us_width_class(&self) -> u16 {
        field(self.0, 6)
    }

    /// The embedding licensing rights.
    pub fn fs_type(&self) -> u16 {
        field(self.0, 8)
    }

    /// The thickness of the strikeout stroke.
    pub fn y_strikeout_size(&self) -> i16 {
        field(self.0, 26)
    }

    /// The position of the top of the strikeout stroke above the baseline.
    pub fn y_strikeout_position(&self) -> i16 {
        field(self.0, 28)
    }

    /// The font selection flags, such as [`Os2::ITALIC`], reserved bits included.
    pub fn fs_selection(&self) -> u16 {
        field(self.0, 62)
    }

    /// The typographic ascender.
    pub fn s_typo_ascender(&self) -> i16 {
        field(self.0, 68)
    }

    /// The typographic descender, usually negative.
    pub fn s_typo_descender(&self) -> i16 {
        field(self.0, 70)
    }

    /// The typographic line gap.
    pub fn s_typo_line_gap(&self) -> i16 {
        field(self.0, 72)
    }

    /// The ascent of the clipping region on Windows.
    pub fn us_win_ascent(&self) -> u16 {
        field(self.0, 74)
    }

    /// The descent of the clipping region on Windows, positive downwards.
    pub fn us_win_descent(&self) -> u16 {
        field(self.0, 76)
    }

    /// The height of lowercase letters such as x (version 2).
    pub fn sx_height(&self) -> Option<i16> {
        self.since(2, 86)
    }

    /// The height of uppercase letters such as H (version 2).
    pub fn s_cap_height(&self) -> Option<i16> {
        self.since(2, 88)
    }

    /// A field that versions from `version` on have at `offset`.
    fn since(&self, version: u16, offset: usize) -> Option<i16> {
        (self.version() >= version)
            .then(|| read(self.0, offset))
            .flatten()
    }
}
