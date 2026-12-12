//! The FDSelect of CID-keyed CFF fonts: glyphs to Font DICTs.

use super::{Error, GlyphId};
use crate::fonts::sfnt::read::read;

#[derive(Clone, Copy)]
pub(crate) enum FdSelect<'a> {
    /// Format 0: a Font DICT index for each glyph.
    Format0(&'a [u8]),
    /// Format 3: ranges of a first glyph (u16) and a Font DICT index (u8).
    Format3(&'a [[u8; 3]]),
    /// Format 4: ranges of a first glyph (u32) and a Font DICT index (u16).
    Format4(&'a [[u8; 6]]),
}

impl<'a> FdSelect<'a> {
    pub(crate) fn read(data: &'a [u8]) -> Result<Self, Error> {
        let format = *data.first().ok_or(Error::OutOfBounds)?;
        match format {
            0 => Ok(Self::Format0(data.get(1..).unwrap_or_default())),
            3 => ranges(data, 2).map(|ranges| Self::Format3(ranges.as_chunks().0)),
            4 => ranges(data, 4).map(|ranges| Self::Format4(ranges.as_chunks().0)),
            _ => Err(Error::InvalidFormat(format)),
        }
    }

    /// The index of the Font DICT of `glyph`.
    pub(crate) fn font_index(&self, glyph: GlyphId) -> Option<u16> {
        let gid = glyph.to_u32();
        match *self {
            Self::Format0(fds) => fds.get(gid as usize).map(|&fd| u16::from(fd)),
            Self::Format3(ranges) => {
                let first = |range: &[u8; 3]| u32::from(u16::from_be_bytes([range[0], range[1]]));
                let index = range_index(ranges, |range| first(range).cmp(&gid));
                ranges.get(index).map(|range| u16::from(range[2]))
            }
            Self::Format4(ranges) => {
                let first =
                    |range: &[u8; 6]| u32::from_be_bytes([range[0], range[1], range[2], range[3]]);
                let index = range_index(ranges, |range| first(range).cmp(&gid));
                ranges
                    .get(index)
                    .map(|range| u16::from_be_bytes([range[4], range[5]]))
            }
        }
    }
}

/// The bytes of the ranges of format 3 or 4, whose range count has
/// `count_size` bytes: none if they run past the data. The format, the count
/// and the sentinel must fit.
fn ranges(data: &[u8], count_size: usize) -> Result<&[u8], Error> {
    if data.len() < 1 + 2 * count_size {
        return Err(Error::OutOfBounds);
    }
    let (count, range_size) = if count_size == 2 {
        (read::<u16>(data, 1).map(u32::from), 3)
    } else {
        (read::<u32>(data, 1), 6)
    };
    let start = 1 + count_size;
    let len = (count.unwrap_or_default() as usize).saturating_mul(range_size);
    Ok(start
        .checked_add(len)
        .and_then(|end| data.get(start..end))
        .unwrap_or_default())
}

/// The range that holds a glyph: found by binary search, which settles
/// on the last range starting before the glyph, as read-fonts searches.
fn range_index<T>(ranges: &[T], compare: impl FnMut(&T) -> std::cmp::Ordering) -> usize {
    match ranges.binary_search_by(compare) {
        Ok(index) => index,
        Err(index) => index.saturating_sub(1),
    }
}
