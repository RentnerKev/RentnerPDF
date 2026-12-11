//! The `avar` table: the mapping of normalized axis coordinates, version 1
//! (segment maps) and version 2 (an item variation store over all axes).

use super::ReadError;
use super::fixed::{F2Dot14, Fixed};
use super::read::{field, read};
use super::variations::{DeltaSetIndexMap, ItemVariationStore, resolve};

/// The `avar` table.
#[derive(Clone, Copy)]
pub(crate) struct Avar<'a>(&'a [u8]);

impl<'a> Avar<'a> {
    /// version, reserved and axisCount.
    const SIZE: usize = 8;

    pub(crate) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    pub(crate) fn is_version_1_0(&self) -> bool {
        field::<u16>(self.0, 0) == 1 && field::<u16>(self.0, 2) == 0
    }

    /// The segment maps, which run to the end of the table.
    fn segment_data(&self) -> &'a [u8] {
        self.0.get(Self::SIZE..).unwrap_or_default()
    }

    /// The segment map of the axis at `index`, found by walking the maps
    /// before it; `None` past the end of the table. The axis count of the
    /// table does not bound the index.
    pub(crate) fn segment_map(&self, index: usize) -> Option<Result<SegmentMap<'a>, ReadError>> {
        let data = self.segment_data();
        if data.is_empty() {
            return None;
        }
        let mut pos = 0usize;
        for _ in 0..index {
            pos = pos.checked_add(SegmentMap::len_at(data, pos)?)?;
        }
        data.get(pos..).map(SegmentMap::read)
    }

    /// The end of the segment maps that the axis count covers: after the
    /// header if a map length cannot be read.
    fn segment_maps_end(&self) -> usize {
        let data = self.segment_data();
        let count: u16 = field(self.0, 6);
        let mut pos = 0usize;
        for _ in 0..count {
            match SegmentMap::len_at(data, pos).and_then(|len| pos.checked_add(len)) {
                Some(end) => pos = end,
                None => return Self::SIZE,
            }
        }
        Self::SIZE + pos
    }

    /// The 32-bit offset that follows the segment maps by `skip` bytes in
    /// version 2; `None` in other versions, past the table, or when null.
    fn version_2_offset(&self, skip: usize) -> Option<u32> {
        if field::<u16>(self.0, 0) != 2 {
            return None;
        }
        let offset: u32 = read(self.0, self.segment_maps_end().checked_add(skip)?)?;
        (offset != 0).then_some(offset)
    }

    /// The map from axis indices to delta-set indices (version 2).
    pub(crate) fn axis_index_map(&self) -> Option<Result<DeltaSetIndexMap<'a>, ReadError>> {
        let offset = self.version_2_offset(0)?;
        Some(resolve(self.0, offset).and_then(DeltaSetIndexMap::read))
    }

    /// The item variation store of the axis deltas (version 2).
    pub(crate) fn var_store(&self) -> Option<Result<ItemVariationStore<'a>, ReadError>> {
        let offset = self.version_2_offset(4)?;
        Some(resolve(self.0, offset).and_then(ItemVariationStore::read))
    }
}

/// The segment map of an axis: pairs of normalized coordinates, from and to.
#[derive(Clone, Copy)]
pub(crate) struct SegmentMap<'a>(&'a [u8]);

impl<'a> SegmentMap<'a> {
    /// The size of the map at `pos`, from its count.
    fn len_at(data: &[u8], pos: usize) -> Option<usize> {
        let count: u16 = read(data, pos)?;
        Some(usize::from(count) * 4 + 2)
    }

    fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        let count: u16 = read(data, 0).ok_or(ReadError::OutOfBounds)?;
        data.get(2..2 + usize::from(count) * 4)
            .map(Self)
            .ok_or(ReadError::OutOfBounds)
    }

    fn from(&self, index: usize) -> Fixed {
        F2Dot14::from_bits(field(self.0, index * 4)).to_fixed()
    }

    fn to(&self, index: usize) -> Fixed {
        F2Dot14::from_bits(field(self.0, index * 4 + 2)).to_fixed()
    }

    /// The mapped coordinate, as HarfBuzz maps it: the -1 and 1 caps are
    /// trimmed, coordinates at a map point take its value (the middle of
    /// three, toward 0 of two), others are interpolated or shifted along.
    pub(crate) fn apply(&self, coord: Fixed) -> Fixed {
        let len = self.0.len() / 4;
        if len < 2 {
            return if len == 0 {
                coord
            } else {
                coord - self.from(0) + self.to(0)
            };
        }
        let neg1 = Fixed::from_i32(-1);
        let pos1 = Fixed::from_i32(1);
        let mut start = 0usize;
        let mut end = len;
        if self.from(start) == neg1 && self.to(start) == neg1 && self.from(start + 1) == neg1 {
            start += 1;
        }
        if self.from(end - 1) == pos1 && self.to(end - 1) == pos1 && self.from(end - 2) == pos1 {
            end -= 1;
        }
        let mut i = start;
        while i < end {
            if coord == self.from(i) {
                break;
            }
            i += 1;
        }
        if i < end {
            let mut j = i;
            while j + 1 < end && coord == self.from(j + 1) {
                j += 1;
            }
            if i == j {
                return self.to(i);
            }
            if i + 2 == j {
                return self.to(i + 1);
            }
            if coord < Fixed::ZERO {
                return self.to(j);
            }
            if coord > Fixed::ZERO {
                return self.to(i);
            }
            let ti = self.to(i);
            let tj = self.to(j);
            return if ti.abs() < tj.abs() { ti } else { tj };
        }
        let mut k = start;
        while k < end {
            if coord < self.from(k) {
                break;
            }
            k += 1;
        }
        if k == 0 {
            return coord - self.from(0) + self.to(0);
        }
        if k == end {
            return coord - self.from(end - 1) + self.to(end - 1);
        }
        let (bf, bt) = (self.from(k - 1), self.to(k - 1));
        let (af, at) = (self.from(k), self.to(k));
        bt + (at - bt).mul_div(coord - bf, af - bf)
    }
}
