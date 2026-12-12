use crate::fonts::ps::Index;
use crate::fonts::sfnt::read::{Array, Cursor, Records, read};
use crate::fonts::sfnt::{F2Dot14, VarcError};

use super::Work;

pub(super) fn offset(data: &[u8], at: usize) -> Option<&[u8]> {
    let displacement = read::<u32>(data, at)? as usize;
    if displacement == 0 {
        None
    } else {
        data.get(displacement..)
    }
}

pub(super) fn uint24(cursor: &mut Cursor<'_>) -> Option<u32> {
    let bytes = cursor.read_bytes(3)?;
    Some(u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]))
}

pub(super) fn uint32var(cursor: &mut Cursor<'_>) -> Option<u32> {
    let prefix = cursor.read::<u8>()?;
    let following = prefix.leading_ones();
    if following >= 4 {
        return cursor.read();
    }
    let mut value = u32::from(prefix & ((1 << (7 - following)) - 1));
    for _ in 0..following {
        value = (value << 8) | u32::from(cursor.read::<u8>()?);
    }
    Some(value)
}

/// The run state for a tuple. A run can cross variation-region boundaries.
#[derive(Default)]
pub(super) struct Packed {
    left: u8,
    kind: u8,
}

impl Packed {
    pub(super) fn has_values(&self, cursor: &Cursor<'_>) -> bool {
        self.left != 0 || cursor.has_remaining()
    }

    pub(super) fn next(&mut self, cursor: &mut Cursor<'_>) -> Option<i32> {
        if self.left == 0 {
            let code = cursor.read::<u8>()?;
            self.left = (code & 63) + 1;
            self.kind = code >> 6;
        }
        self.left -= 1;
        match self.kind {
            0 => cursor.read::<i8>().map(i32::from),
            1 => cursor.read::<i16>().map(i32::from),
            2 => Some(0),
            _ => cursor.read(),
        }
    }
}

/// A store addressed by outer and inner indices, containing one tuple of deltas
/// for each active region instead of one delta per region.
pub(super) struct VariationStore<'a> {
    data: &'a [u8],
    regions: &'a [u8],
    subtables: Array<'a, u32>,
}

impl<'a> VariationStore<'a> {
    pub(super) fn read(data: &'a [u8]) -> Option<Self> {
        if read::<u16>(data, 0)? != 1 {
            return None;
        }
        let count = usize::from(read::<u16>(data, 6)?);
        let subtables = Array::<u32>::new(data, 8, count);
        if subtables.len() != count {
            return None;
        }
        Some(Self {
            data,
            regions: offset(data, 2)?,
            subtables,
        })
    }

    pub(super) fn add(
        &self,
        index: u32,
        coords: &[F2Dot14],
        output: &mut [f32],
        work: &mut Work,
    ) -> Result<(), VarcError> {
        let start = self
            .subtables
            .get((index >> 16) as usize)
            .ok_or(VarcError::InvalidData)?;
        let item = self
            .data
            .get(start as usize..)
            .ok_or(VarcError::InvalidData)?;
        if read::<u8>(item, 0) != Some(1) {
            return Err(VarcError::InvalidData);
        }
        let count = usize::from(read::<u16>(item, 1).ok_or(VarcError::InvalidData)?);
        let regions = Array::<u16>::new(item, 3, count);
        let delta_index = Index::new_cff2(item.get(3 + 2 * count..).ok_or(VarcError::InvalidData)?)
            .map_err(|_| VarcError::InvalidData)?;
        let deltas = delta_index
            .get((index & 0xFFFF) as usize)
            .map_err(|_| VarcError::InvalidData)?;
        work.spend(count.saturating_mul(output.len() + 1))?;
        let mut reader = Packed::default();
        let mut cursor = Cursor::new(deltas);
        let mut sum = vec![0.0; output.len()];
        for i in 0..count {
            let region = regions.get(i).ok_or(VarcError::InvalidData)?;
            let scalar = self.scalar(region, coords, work)?;
            for value in &mut sum {
                let delta = reader.next(&mut cursor).ok_or(VarcError::InvalidData)?;
                *value += delta as f32 * scalar;
            }
        }
        for (value, delta) in output.iter_mut().zip(sum) {
            *value += delta;
        }
        Ok(())
    }

    fn scalar(&self, index: u16, coords: &[F2Dot14], work: &mut Work) -> Result<f32, VarcError> {
        let count = usize::from(read::<u16>(self.regions, 0).ok_or(VarcError::InvalidData)?);
        let start = Array::<u32>::new(self.regions, 2, count)
            .get(usize::from(index))
            .ok_or(VarcError::InvalidData)?;
        let region = self
            .regions
            .get(start as usize..)
            .ok_or(VarcError::InvalidData)?;
        let count = usize::from(read::<u16>(region, 0).ok_or(VarcError::InvalidData)?);
        let axes = Records::new(region, 2, count, 8);
        if axes.len() != count {
            return Err(VarcError::InvalidData);
        }
        work.spend(count)?;
        let mut scalar = 1.0;
        for axis in axes.iter() {
            let index = usize::from(u16::from_be_bytes([axis[0], axis[1]]));
            let coord = f32::from(coords.get(index).copied().unwrap_or_default().to_bits());
            let start = f32::from(i16::from_be_bytes([axis[2], axis[3]]));
            let peak = f32::from(i16::from_be_bytes([axis[4], axis[5]]));
            let end = f32::from(i16::from_be_bytes([axis[6], axis[7]]));
            if peak == 0.0 || start > peak || peak > end || (start < 0.0 && end > 0.0) {
                continue;
            }
            if coord == peak {
                continue;
            }
            if coord <= start || coord >= end {
                return Ok(0.0);
            }
            scalar *= if coord < peak {
                (coord - start) / (peak - start)
            } else {
                (end - coord) / (end - peak)
            };
        }
        Ok(scalar)
    }
}
