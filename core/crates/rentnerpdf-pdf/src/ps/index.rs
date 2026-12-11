//! CFF INDEX structures and the CFF header, read as read-fonts reads them.

use super::Error;
use crate::sfnt::read::read;

/// An INDEX: an array of variable-sized objects.
#[derive(Copy, Clone, Default)]
pub(crate) enum Index<'a> {
    /// An INDEX of two zero bytes, which [`Index::new`] reads as empty.
    #[default]
    Empty,
    Objects(IndexData<'a>),
}

/// The object count and 1-based offsets of a CFF or CFF2 INDEX.
#[derive(Copy, Clone)]
pub(crate) struct IndexData<'a> {
    count: u32,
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
        IndexData::read(data, false).map(Self::Objects)
    }

    /// The INDEX in a CFF2 table, whose object count occupies four bytes.
    pub(crate) fn new_cff2(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() == 4 && read::<u32>(data, 0) == Some(0) {
            return Ok(Self::Empty);
        }
        IndexData::read(data, true).map(Self::Objects)
    }

    pub(crate) fn count(&self) -> u32 {
        match self {
            Self::Empty => 0,
            Self::Objects(index) => index.count,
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
            Self::Objects(objects) => objects.get(index),
        }
    }
}

impl<'a> IndexData<'a> {
    /// Reads the INDEX at the start of `data`; at least the count and the
    /// offset size must be present.
    pub(crate) fn read(data: &'a [u8], cff2: bool) -> Result<Self, Error> {
        let count = if cff2 {
            read::<u32>(data, 0)
        } else {
            read::<u16>(data, 0).map(u32::from)
        }
        .ok_or(Error::OutOfBounds)?;
        let count_size = if cff2 { 4 } else { 2 };
        let off_size = *data.get(count_size).ok_or(Error::OutOfBounds)?;
        let offsets_start = count_size + 1;
        let offsets_end = (count as usize)
            .saturating_add(1)
            .saturating_mul(usize::from(off_size))
            .saturating_add(offsets_start);
        Ok(Self {
            count,
            off_size,
            offsets: data.get(offsets_start..offsets_end).unwrap_or_default(),
            data: data.get(offsets_end..).unwrap_or_default(),
        })
    }

    /// The size of a CFF1 INDEX in bytes, including its last object.
    fn cff1_size(&self) -> Result<usize, Error> {
        if self.count == 0 {
            // Only the count.
            return Ok(2);
        }
        let end = self
            .offset(self.count as usize)
            .map_err(|_| Error::OutOfBounds)?;
        // Wraps where read-fonts' release build wraps, on 32-bit targets.
        Ok((3 + self.offsets.len()).wrapping_add(end))
    }

    pub(crate) fn count(&self) -> u32 {
        self.count
    }

    /// The offset of the object at `index` from the start of the data.
    fn offset(&self, index: usize) -> Result<usize, Error> {
        // There are `count + 1` offsets, relative to the byte before the data.
        if index > self.count as usize {
            return Err(Error::OutOfBounds);
        }
        let position = index
            .checked_mul(usize::from(self.off_size))
            .ok_or(Error::OutOfBounds)?;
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
        let next = index.checked_add(1).ok_or(Error::OutOfBounds)?;
        let end = self.offset(next)?;
        self.data.get(start..end).ok_or(Error::OutOfBounds)
    }
}

/// The INDEXes after the header of a CFF table and its Name INDEX.
#[derive(Copy, Clone)]
pub(crate) struct CffTable<'a> {
    pub(crate) top_dicts: IndexData<'a>,
    pub(crate) strings: IndexData<'a>,
    pub(crate) global_subrs: IndexData<'a>,
}

impl<'a> CffTable<'a> {
    pub(crate) fn read(data: &'a [u8]) -> Result<Self, Error> {
        // major, minor, hdrSize, offSize; the INDEXes follow the header.
        if data.len() < 4 {
            return Err(Error::OutOfBounds);
        }
        let header_size = usize::from(data[2]).max(4);
        let data = data.get(header_size..).unwrap_or_default();
        let names = IndexData::read(data, false)?;
        let data = data
            .get(names.cff1_size()?..)
            .ok_or(Error::OutOfBounds)?;
        let top_dicts = IndexData::read(data, false)?;
        let data = data
            .get(top_dicts.cff1_size()?..)
            .ok_or(Error::OutOfBounds)?;
        let strings = IndexData::read(data, false)?;
        let data = data
            .get(strings.cff1_size()?..)
            .ok_or(Error::OutOfBounds)?;
        let global_subrs = IndexData::read(data, false)?;
        Ok(Self {
            top_dicts,
            strings,
            global_subrs,
        })
    }
}

/// The Top DICT and global subroutines from the CFF2 header.
pub(crate) fn cff2_header(data: &[u8]) -> Result<(&[u8], Index<'_>), Error> {
    let length = usize::from(read::<u16>(data, 3).ok_or(Error::OutOfBounds)?);
    let start = usize::from(data[2]).max(5);
    let end = start + length;
    let top = data.get(start..end).ok_or(Error::OutOfBounds)?;
    let global_subrs = IndexData::read(data.get(end..).ok_or(Error::OutOfBounds)?, true)?;
    Ok((top, Index::Objects(global_subrs)))
}
