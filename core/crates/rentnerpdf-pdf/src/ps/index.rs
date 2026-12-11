//! CFF INDEX structures and the CFF header, read as read-fonts reads them.

use super::Error;
use crate::sfnt::read::read;

/// An INDEX: an array of variable-sized objects.
#[derive(Copy, Clone, Default)]
pub(crate) enum Index<'a> {
    /// An INDEX of two zero bytes, which [`Index::new`] reads as empty.
    #[default]
    Empty,
    Format1(Index1<'a>),
}

/// A non-empty INDEX of CFF version 1.
#[derive(Copy, Clone)]
pub(crate) struct Index1<'a> {
    count: u16,
    off_size: u8,
    /// The `count + 1` offsets, or nothing if they lie past the data.
    offsets: &'a [u8],
    /// The data after the offsets.
    data: &'a [u8],
}

impl<'a> Index<'a> {
    /// The INDEX at the start of `data`; two zero bytes are an empty INDEX.
    pub(crate) fn new(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() == 2 && read::<u16>(data, 0) == Some(0) {
            return Ok(Self::Empty);
        }
        Index1::read(data).map(Self::Format1)
    }

    pub(crate) fn count(&self) -> u32 {
        match self {
            Self::Empty => 0,
            Self::Format1(index) => u32::from(index.count),
        }
    }

    /// The bias that subroutine numbers in charstrings are relative to.
    pub(crate) fn subr_bias(&self) -> i32 {
        match self.count() {
            0..1240 => 107,
            1240..33900 => 1131,
            _ => 32768,
        }
    }

    /// The object at `index`.
    pub(crate) fn get(&self, index: usize) -> Result<&'a [u8], Error> {
        match self {
            Self::Empty => Err(Error::OutOfBounds),
            Self::Format1(index1) => index1.get(index),
        }
    }
}

impl<'a> Index1<'a> {
    /// Reads the INDEX at the start of `data`; at least the count and the
    /// offset size must be present.
    pub(crate) fn read(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() < 3 {
            return Err(Error::OutOfBounds);
        }
        let count = read::<u16>(data, 0).unwrap_or_default();
        let off_size = data[2];
        let offsets_end = (usize::from(count) + 1)
            .saturating_mul(usize::from(off_size))
            .saturating_add(3);
        Ok(Self {
            count,
            off_size,
            offsets: data.get(3..offsets_end).unwrap_or_default(),
            data: data.get(offsets_end..).unwrap_or_default(),
        })
    }

    /// The size of the INDEX in bytes, including its last object.
    pub(crate) fn size_in_bytes(&self) -> Result<usize, Error> {
        if self.count == 0 {
            // Only the count.
            return Ok(2);
        }
        let end = self
            .offset(usize::from(self.count))
            .map_err(|_| Error::OutOfBounds)?;
        // Wraps where read-fonts' release build wraps, on 32-bit targets.
        Ok((3 + self.offsets.len()).wrapping_add(end))
    }

    pub(crate) fn count(&self) -> u16 {
        self.count
    }

    /// The offset of the object at `index` from the start of the data.
    fn offset(&self, index: usize) -> Result<usize, Error> {
        // There are `count + 1` offsets, relative to the byte before the data.
        if index > usize::from(self.count) {
            return Err(Error::OutOfBounds);
        }
        let position = index * usize::from(self.off_size);
        let offset = match self.off_size {
            1 => read::<u8>(self.offsets, position).map(u32::from),
            2 => read::<u16>(self.offsets, position).map(u32::from),
            3 => position
                .checked_add(3)
                .and_then(|end| self.offsets.get(position..end))
                .map(|bytes| {
                    bytes
                        .iter()
                        .fold(0, |value, &byte| value << 8 | u32::from(byte))
                }),
            4 => read::<u32>(self.offsets, position),
            size => return Err(Error::InvalidIndexOffsetSize(size)),
        }
        .ok_or(Error::OutOfBounds)?;
        (offset as usize)
            .checked_sub(1)
            .ok_or(Error::ZeroOffsetInIndex)
    }

    pub(crate) fn get(&self, index: usize) -> Result<&'a [u8], Error> {
        let start = self.offset(index)?;
        let end = self.offset(index + 1)?;
        self.data.get(start..end).ok_or(Error::OutOfBounds)
    }
}

/// The INDEXes after the header of a CFF table and its Name INDEX.
#[derive(Copy, Clone)]
pub(crate) struct CffTable<'a> {
    pub(crate) top_dicts: Index1<'a>,
    pub(crate) strings: Index1<'a>,
    pub(crate) global_subrs: Index1<'a>,
}

impl<'a> CffTable<'a> {
    pub(crate) fn read(data: &'a [u8]) -> Result<Self, Error> {
        // major, minor, hdrSize, offSize; the INDEXes follow the header.
        if data.len() < 4 {
            return Err(Error::OutOfBounds);
        }
        let header_size = usize::from(data[2]).max(4);
        let data = data.get(header_size..).unwrap_or_default();
        let names = Index1::read(data)?;
        let data = data
            .get(names.size_in_bytes()?..)
            .ok_or(Error::OutOfBounds)?;
        let top_dicts = Index1::read(data)?;
        let data = data
            .get(top_dicts.size_in_bytes()?..)
            .ok_or(Error::OutOfBounds)?;
        let strings = Index1::read(data)?;
        let data = data
            .get(strings.size_in_bytes()?..)
            .ok_or(Error::OutOfBounds)?;
        let global_subrs = Index1::read(data)?;
        Ok(Self {
            top_dicts,
            strings,
            global_subrs,
        })
    }
}
