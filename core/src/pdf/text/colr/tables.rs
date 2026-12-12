//! COLR glyph records, clip lists, variation tables and the default CPAL palette.

use std::cmp::Ordering;
use std::ops::Range;

use crate::fonts::sfnt::read::{Array, read};
use crate::fonts::sfnt::variations::{DeltaSetIndex, DeltaSetIndexMap, ItemVariationStore};
use crate::fonts::sfnt::{F2Dot14, FontRef, GlyphId, Tag};
use crate::geometry::matrix::Bounds;

/// A glyph's root paint or its ordered list of COLRv0 layers.
pub(super) enum Root {
    V0(Range<usize>),
    V1(usize),
}

#[derive(Clone, Copy)]
pub(super) struct Colr<'a>(&'a [u8]);

impl<'a> Colr<'a> {
    pub(super) fn new(font: &FontRef<'a>) -> Option<Self> {
        let data = font.table_data(Tag::new(b"COLR"))?;
        (data.len() >= 14).then_some(Self(data))
    }

    pub(super) fn root(self, glyph: GlyphId) -> Option<Root> {
        if let Some(offset) = self.v1_base(glyph) {
            return Some(Root::V1(offset));
        }
        let glyph = u16::try_from(glyph.to_u32()).ok()?;
        let count = usize::from(read::<u16>(self.0, 2)?);
        let start = offset32(self.0, 4)?;
        let records = records::<6>(self.0, start, count)?;
        let index = records.binary_search_by_key(&glyph, glyph_key).ok()?;
        let record = records.get(index)?;
        let start = usize::from(read::<u16>(record, 2)?);
        let count = usize::from(read::<u16>(record, 4)?);
        Some(Root::V0(start..start + count))
    }

    pub(super) fn v0_layer(self, index: usize) -> Option<(GlyphId, u16)> {
        let count = usize::from(read::<u16>(self.0, 12)?);
        let layers = records::<4>(self.0, offset32(self.0, 8)?, count)?;
        let layer = layers.get(index)?;
        Some((GlyphId::new(u32::from(glyph_key(layer))), read(layer, 2)?))
    }

    pub(super) fn v1_base(self, glyph: GlyphId) -> Option<usize> {
        let glyph = u16::try_from(glyph.to_u32()).ok()?;
        let list = self.v1_offset(14)?;
        let count = read::<u32>(self.0, list)? as usize;
        let records = records::<6>(self.0, list.checked_add(4)?, count)?;
        let index = records.binary_search_by_key(&glyph, glyph_key).ok()?;
        let offset = list.checked_add(offset32(records.get(index)?, 2)?)?;
        self.paint(offset)?;
        Some(offset)
    }

    pub(super) fn v1_layer(self, index: usize) -> Option<usize> {
        let list = self.v1_offset(18)?;
        let count = read::<u32>(self.0, list)? as usize;
        let offsets = Array::<u32>::new(self.0, list.checked_add(4)?, count);
        let offset = offsets.get(index)?;
        relative(list, offset as usize)
    }

    pub(super) fn clip(self, glyph: GlyphId, variations: &Variations<'_>) -> Option<Bounds> {
        let glyph = u16::try_from(glyph.to_u32()).ok()?;
        let list = self.v1_offset(22)?;
        let count = read::<u32>(self.0, list.checked_add(1)?)? as usize;
        let records = records::<7>(self.0, list.checked_add(5)?, count)?;
        let index = records
            .binary_search_by(|record| {
                let first = glyph_key(record);
                let last = u16::from_be_bytes([record[2], record[3]]);
                if first > glyph {
                    Ordering::Greater
                } else if last < glyph {
                    Ordering::Less
                } else {
                    Ordering::Equal
                }
            })
            .ok()?;
        let offset = relative(list, offset24(records.get(index)?, 4)?)?;
        let clip = self.0.get(offset..)?;
        let deltas = match *clip.first()? {
            1 => [0.0; 4],
            2 => variations.deltas(read(clip, 9)?),
            _ => return None,
        };
        let coordinate = |index: usize| {
            Some(f32::from(read::<i16>(clip, 1 + index * 2)?) + *deltas.get(index)? as f32)
        };
        Some(Bounds::from_ltrb(
            coordinate(0)?,
            coordinate(1)?,
            coordinate(2)?,
            coordinate(3)?,
        ))
    }

    pub(super) fn paint(self, offset: usize) -> Option<&'a [u8]> {
        let data = self.0.get(offset..)?;
        // Minimum record lengths, including the format byte. Child offsets
        // resolve relative to the record that contains them.
        const SIZE: [usize; 33] = [
            0, 6, 5, 9, 16, 20, 16, 20, 12, 16, 6, 3, 7, 7, 8, 12, 8, 12, 12, 16, 6, 10, 10, 14, 6,
            10, 10, 14, 8, 12, 12, 16, 8,
        ];
        let size = *SIZE.get(usize::from(*data.first()?))?;
        (size != 0 && data.len() >= size).then_some(data)
    }

    pub(super) fn at(self, offset: usize) -> Option<&'a [u8]> {
        self.0.get(offset..)
    }

    fn v1_offset(self, field: usize) -> Option<usize> {
        (read::<u16>(self.0, 0)? >= 1).then_some(())?;
        offset32(self.0, field)
    }
}

pub(super) struct Variations<'a> {
    map: Option<DeltaSetIndexMap<'a>>,
    store: Option<ItemVariationStore<'a>>,
    coords: &'a [F2Dot14],
}

impl<'a> Variations<'a> {
    pub(super) fn new(colr: Colr<'a>, coords: &'a [F2Dot14]) -> Self {
        let table = |field| colr.at(colr.v1_offset(field)?);
        Self {
            map: table(26).and_then(|data| DeltaSetIndexMap::read(data).ok()),
            store: table(30).and_then(|data| ItemVariationStore::read(data).ok()),
            coords,
        }
    }

    pub(super) fn deltas<const N: usize>(&self, base: u32) -> [f64; N] {
        let mut deltas = [0.0; N];
        let Some(store) = self.store.filter(|_| !self.coords.is_empty()) else {
            return deltas;
        };
        let count = ((u32::MAX - base) as usize).min(N);
        for (index, delta) in deltas.iter_mut().enumerate().take(count) {
            let index = base + index as u32;
            let mapped = match self.map {
                Some(map) => map.get(index),
                None => Ok(DeltaSetIndex {
                    outer: 0,
                    inner: index as u16,
                }),
            };
            *delta = mapped
                .and_then(|index| store.compute_float_delta(index, self.coords))
                .unwrap_or_default();
        }
        deltas
    }
}

pub(super) struct Palette<'a>(&'a [[u8; 4]]);

impl<'a> Palette<'a> {
    pub(super) fn new(font: &FontRef<'a>) -> Option<Self> {
        let data = font.table_data(Tag::new(b"CPAL"))?;
        let entry_count = usize::from(read::<u16>(data, 2)?);
        let palette_count = usize::from(read::<u16>(data, 4)?);
        let color_count = usize::from(read::<u16>(data, 6)?);
        let indices = Array::<u16>::new(data, 12, palette_count);
        let first = usize::from(indices.get(0)?);
        let records = records::<4>(data, offset32(data, 8)?, color_count)?;
        Some(Self(records.get(first..first + entry_count)?))
    }

    pub(super) fn rgba(&self, index: u16) -> Option<[u8; 4]> {
        let [b, g, r, a] = *self.0.get(usize::from(index))?;
        Some([r, g, b, a])
    }
}

fn glyph_key<const N: usize>(record: &[u8; N]) -> u16 {
    read(record, 0).unwrap_or_default()
}

pub(super) fn records<const N: usize>(
    data: &[u8],
    start: usize,
    count: usize,
) -> Option<&[[u8; N]]> {
    let end = start.checked_add(count.checked_mul(N)?)?;
    Some(data.get(start..end)?.as_chunks::<N>().0)
}

fn offset32(data: &[u8], at: usize) -> Option<usize> {
    let offset = read::<u32>(data, at)? as usize;
    (offset != 0).then_some(offset)
}

pub(super) fn offset24(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(3)?)?;
    Some((usize::from(bytes[0]) << 16) | (usize::from(bytes[1]) << 8) | usize::from(bytes[2]))
}

pub(super) fn relative(base: usize, offset: usize) -> Option<usize> {
    (offset != 0).then_some(())?;
    base.checked_add(offset)
}
