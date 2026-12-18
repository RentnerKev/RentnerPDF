//! Item variation stores and delta-set index maps, which `HVAR`, `MVAR` and
//! `avar` (version 2) share.
//!
//! The stores compute deltas as `read-fonts`' `ItemVariationStore` does: the
//! region scalars in 16.16 (or in single precision for the float deltas), a
//! missing item variation data subtable meaning no delta, and a region list
//! that does not fit its table reading as regions without axes.

use super::ReadError;
use super::fixed::{F2Dot14, Fixed};
use super::read::{Array, Cursor, field, read};

/// The outer and inner index of a delta set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DeltaSetIndex {
    pub(crate) outer: u16,
    pub(crate) inner: u16,
}

impl DeltaSetIndex {
    /// The index that marks an item without variations.
    const NO_VARIATION: Self = Self {
        outer: 0xFFFF,
        inner: 0xFFFF,
    };
}

/// A map from glyph or axis indices to delta-set indices.
#[derive(Clone, Copy)]
pub(crate) struct DeltaSetIndexMap<'a> {
    entry_format: u8,
    map_count: u32,
    map_data: &'a [u8],
}

impl<'a> DeltaSetIndexMap<'a> {
    pub(crate) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        let format: u8 = read(data, 0).ok_or(ReadError::OutOfBounds)?;
        let (map_count, header): (u32, usize) = match format {
            0 if data.len() >= 4 => (u32::from(field::<u16>(data, 2)), 4),
            1 if data.len() >= 6 => (field::<u32>(data, 2), 6),
            0 | 1 => return Err(ReadError::OutOfBounds),
            _ => return Err(ReadError::UnknownFormat(u16::from(format))),
        };
        let entry_format = field::<u8>(data, 1) & 0x3F;
        let entry_size = usize::from(entry_size(entry_format));
        let map_data = usize::try_from(map_count)
            .ok()
            .and_then(|count| count.checked_mul(entry_size))
            .and_then(|len| data.get(header..header.checked_add(len)?))
            .unwrap_or_default();
        Ok(Self {
            entry_format,
            map_count,
            map_data,
        })
    }

    /// The delta-set index of `index`; an index past the map takes the last
    /// entry, and a map without entries maps the index to itself.
    pub(crate) fn get(&self, index: u32) -> Result<DeltaSetIndex, ReadError> {
        if self.map_count == 0 {
            return Ok(DeltaSetIndex {
                outer: (index >> 16) as u16,
                inner: index as u16,
            });
        }
        let entry_size = entry_size(self.entry_format);
        let index = index.min(self.map_count - 1);
        let offset = usize::try_from(index)
            .ok()
            .and_then(|index| index.checked_mul(usize::from(entry_size)))
            .ok_or(ReadError::OutOfBounds)?;
        let data = self.map_data;
        let entry = match entry_size {
            1 => read::<u8>(data, offset).map(u32::from),
            2 => read::<u16>(data, offset).map(u32::from),
            3 => data
                .get(offset..offset.checked_add(3).ok_or(ReadError::OutOfBounds)?)
                .map(|bytes| bytes.iter().fold(0, |acc, &b| (acc << 8) | u32::from(b))),
            _ => read::<u32>(data, offset),
        }
        .ok_or(ReadError::OutOfBounds)?;
        let bit_count = (self.entry_format & 0x0F) + 1;
        Ok(DeltaSetIndex {
            outer: (entry >> bit_count) as u16,
            inner: (entry & ((1 << bit_count) - 1)) as u16,
        })
    }
}

/// The size in bytes of an entry of a delta-set index map, from 1 to 4.
fn entry_size(entry_format: u8) -> u8 {
    ((entry_format & 0x30) >> 4) + 1
}

/// An item variation store.
#[derive(Clone, Copy)]
pub(crate) struct ItemVariationStore<'a>(&'a [u8]);

impl<'a> ItemVariationStore<'a> {
    /// format, variationRegionListOffset, itemVariationDataCount.
    const SIZE: usize = 8;

    pub(crate) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    fn region_list(&self) -> Result<RegionList<'a>, ReadError> {
        let offset: u32 = field(self.0, 2);
        RegionList::read(resolve(self.0, offset)?)
    }

    /// The item variation data subtable at `outer`: an error past the
    /// array, `None` for a null offset.
    fn item_data(&self, outer: u16) -> Option<Result<ItemVariationData<'a>, ReadError>> {
        let count: u16 = field(self.0, 6);
        let offsets = Array::<u32>::new(self.0, 8, usize::from(count));
        let Some(offset) = offsets.get(usize::from(outer)) else {
            return Some(Err(ReadError::InvalidCollectionIndex(u32::from(outer))));
        };
        if offset == 0 {
            return None;
        }
        Some(resolve(self.0, offset).and_then(ItemVariationData::read))
    }

    /// The region indices of variation data with deltas supplied separately,
    /// as in CFF2 DICTs and charstrings.
    pub(crate) fn region_indices(
        &self,
        outer: u16,
    ) -> Result<(RegionList<'a>, Array<'a, u16>), ReadError> {
        let data = self.item_data(outer).ok_or(ReadError::NullOffset)??;
        Ok((self.region_list()?, data.region_indexes))
    }

    /// The delta of the delta set at `index` for the normalized
    /// coordinates, in the units of the deltas, rounded.
    pub(crate) fn compute_delta(
        &self,
        index: DeltaSetIndex,
        coords: &[F2Dot14],
    ) -> Result<i32, ReadError> {
        let accum = self.compute_fixed_delta(index, coords)?;
        Ok((accum.wrapping_add(0x8000) >> 16) as i32)
    }

    /// The delta of the delta set at `index` for the normalized
    /// coordinates, in the units of the deltas with 16 fractional bits.
    pub(crate) fn compute_fixed_delta(
        &self,
        index: DeltaSetIndex,
        coords: &[F2Dot14],
    ) -> Result<i64, ReadError> {
        if coords.is_empty() || index == DeltaSetIndex::NO_VARIATION {
            return Ok(0);
        }
        let data = match self.item_data(index.outer) {
            Some(data) => data?,
            None => return Ok(0),
        };
        let regions = self.region_list()?;
        let mut accum = 0i64;
        for (i, delta) in data.delta_set(index.inner).enumerate() {
            let region_index = data.region_indexes.get(i).ok_or(ReadError::OutOfBounds)?;
            let region = regions.get(usize::from(region_index))?;
            let scalar = region.compute_scalar(coords);
            accum = accum.wrapping_add(i64::from(delta) * i64::from(scalar.to_bits()));
        }
        Ok(accum)
    }

    /// The delta of the delta set at `index` in double precision, with the
    /// region scalars in single precision.
    pub(crate) fn compute_float_delta(
        &self,
        index: DeltaSetIndex,
        coords: &[F2Dot14],
    ) -> Result<f64, ReadError> {
        if coords.is_empty() {
            return Ok(0.0);
        }
        let data = match self.item_data(index.outer) {
            Some(data) => data?,
            None => return Ok(0.0),
        };
        let regions = self.region_list()?;
        let mut accum = 0f64;
        for (i, delta) in data.delta_set(index.inner).enumerate() {
            let region_index = data.region_indexes.get(i).ok_or(ReadError::OutOfBounds)?;
            let region = regions.get(usize::from(region_index))?;
            let scalar = region.compute_scalar_f32(coords);
            accum += f64::from(delta) * f64::from(scalar);
        }
        Ok(accum)
    }
}

/// The data at a non-null 32-bit offset from the start of `data`.
pub(crate) fn resolve(data: &[u8], offset: u32) -> Result<&[u8], ReadError> {
    if offset == 0 {
        return Err(ReadError::NullOffset);
    }
    data.get(offset as usize..).ok_or(ReadError::OutOfBounds)
}

/// The variation regions of an item variation store.
pub(crate) struct RegionList<'a> {
    regions: &'a [u8],
    /// The size of a region: 6 bytes per axis.
    region_len: usize,
    axis_count: u16,
}

impl<'a> RegionList<'a> {
    fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < 4 {
            return Err(ReadError::OutOfBounds);
        }
        let axis_count: u16 = field(data, 0);
        let region_count: u16 = field(data, 2);
        let region_len = usize::from(axis_count) * 6;
        let end = usize::from(region_count)
            .checked_mul(region_len)
            .and_then(|len| len.checked_add(4))
            .unwrap_or(usize::MAX);
        // Regions that do not fit the table read as regions without axes.
        Ok(match data.get(4..end) {
            Some(regions) => Self {
                regions,
                region_len,
                axis_count,
            },
            None => Self {
                regions: &[],
                region_len: 0,
                axis_count: 0,
            },
        })
    }

    fn get(&self, index: usize) -> Result<Region<'a>, ReadError> {
        let start = index
            .checked_mul(self.region_len)
            .ok_or(ReadError::OutOfBounds)?;
        let len = usize::from(self.axis_count) * 6;
        let axes = self
            .regions
            .get(start..)
            .and_then(|rest| rest.get(..len))
            .ok_or(ReadError::OutOfBounds)?;
        Ok(Region(axes))
    }

    pub(crate) fn scalar(&self, index: u16, coords: &[F2Dot14]) -> Result<Fixed, ReadError> {
        Ok(self.get(usize::from(index))?.compute_scalar(coords))
    }
}

/// A variation region: start, peak and end coordinates per axis.
struct Region<'a>(&'a [u8]);

impl Region<'_> {
    /// The axes with a peak other than 0, with their index and their start,
    /// peak and end coordinates.
    fn active_axes(&self) -> impl Iterator<Item = (usize, [F2Dot14; 3])> + '_ {
        let (axes, _) = self.0.as_chunks::<6>();
        axes.iter().enumerate().filter_map(|(i, axis)| {
            let coord = |offset| F2Dot14::from_bits(field(axis, offset));
            let peak = coord(2);
            (peak != F2Dot14::ZERO).then(|| (i, [coord(0), peak, coord(4)]))
        })
    }

    fn compute_scalar(&self, coords: &[F2Dot14]) -> Fixed {
        let mut scalar = Fixed::ONE;
        for (i, [start, peak, end]) in self.active_axes() {
            let [start, peak, end] = [start, peak, end].map(F2Dot14::to_fixed);
            if start > peak || peak > end || start < Fixed::ZERO && end > Fixed::ZERO {
                continue;
            }
            let coord = coords.get(i).map_or(Fixed::ZERO, |coord| coord.to_fixed());
            if coord < start || coord > end {
                return Fixed::ZERO;
            } else if coord == peak {
                continue;
            } else if coord < peak {
                scalar = scalar.mul_div(coord - start, peak - start);
            } else {
                scalar = scalar.mul_div(end - coord, end - peak);
            }
        }
        scalar
    }

    fn compute_scalar_f32(&self, coords: &[F2Dot14]) -> f32 {
        let mut scalar = 1.0;
        for (i, [start, peak, end]) in self.active_axes() {
            let [start, peak, end] = [start, peak, end].map(F2Dot14::to_f32);
            if start > peak || peak > end || start < 0.0 && end > 0.0 {
                continue;
            }
            let coord = coords.get(i).map_or(0.0, |coord| coord.to_f32());
            if coord < start || coord > end {
                return 0.0;
            } else if coord == peak {
                continue;
            } else if coord < peak {
                scalar = (scalar * (coord - start)) / (peak - start);
            } else {
                scalar = (scalar * (end - coord)) / (end - peak);
            }
        }
        scalar
    }
}

/// An item variation data subtable: rows of deltas, one per region.
struct ItemVariationData<'a> {
    word_delta_count: u16,
    region_index_count: u16,
    region_indexes: Array<'a, u16>,
    delta_sets: &'a [u8],
}

impl<'a> ItemVariationData<'a> {
    fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < 6 {
            return Err(ReadError::OutOfBounds);
        }
        let item_count: u16 = field(data, 0);
        let word_delta_count: u16 = field(data, 2);
        let region_index_count: u16 = field(data, 4);
        let start = 6 + usize::from(region_index_count) * 2;
        let len =
            row_len(word_delta_count, region_index_count).checked_mul(usize::from(item_count));
        let delta_sets = len
            .and_then(|len| data.get(start..start.checked_add(len)?))
            .unwrap_or_default();
        Ok(Self {
            word_delta_count,
            region_index_count,
            region_indexes: Array::new(data, 6, usize::from(region_index_count)),
            delta_sets,
        })
    }

    /// The deltas of the row `inner`, which end early where the data does.
    fn delta_set(&self, inner: u16) -> impl Iterator<Item = i32> + use<'a> {
        let row_len = row_len(self.word_delta_count, self.region_index_count);
        let long_words = self.word_delta_count & 0x8000 != 0;
        let word_count = self.word_delta_count & 0x7FFF;
        let row = row_len
            .checked_mul(usize::from(inner))
            .and_then(|offset| self.delta_sets.get(offset..))
            .unwrap_or_default();
        let mut cursor = Cursor::new(row);
        (0..self.region_index_count).map_while(move |pos| match (pos >= word_count, long_words) {
            (true, true) | (false, false) => cursor.read::<i16>().map(i32::from),
            (true, false) => cursor.read::<i8>().map(i32::from),
            (false, true) => cursor.read::<i32>(),
        })
    }
}

/// The size of a row of deltas.
fn row_len(word_delta_count: u16, region_index_count: u16) -> usize {
    let long_words = word_delta_count & 0x8000 != 0;
    let (word_size, small_size) = if long_words { (4, 2) } else { (2, 1) };
    let word_count = usize::from(word_delta_count & 0x7FFF);
    let small_count = usize::from(region_index_count).saturating_sub(word_count);
    word_count * word_size + small_count * small_size
}
