use crate::fonts::sfnt::read::{Array, Records, field, read};
use crate::fonts::sfnt::variations::{DeltaSetIndex, ItemVariationStore};
use crate::fonts::sfnt::{FontRef, GlyphId, Location, ReadError};

use super::{table, table16};

impl<'a> FontRef<'a> {
    /// The OpenType glyph definitions used by layout lookups.
    pub fn gdef(&self) -> Result<GlyphDefinitions<'a>, ReadError> {
        GlyphDefinitions::read(self.expect_table(b"GDEF")?)
    }
}

/// Glyph classes, mark filtering sets and positioning variation data.
#[derive(Clone, Copy)]
pub struct GlyphDefinitions<'a> {
    data: &'a [u8],
    minor_version: u16,
}

impl<'a> GlyphDefinitions<'a> {
    pub(crate) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        let major_version = read::<u16>(data, 0).ok_or(ReadError::OutOfBounds)?;
        let minor_version = read::<u16>(data, 2).ok_or(ReadError::OutOfBounds)?;
        if major_version != 1 {
            return Err(ReadError::UnknownFormat(major_version));
        }
        let size = match minor_version {
            0 | 1 => 12,
            2 => 14,
            _ => 18,
        };
        if data.len() < size {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self {
            data,
            minor_version,
        })
    }

    /// The glyph class table used to distinguish base, ligature and mark glyphs.
    pub fn glyph_classes(self) -> Option<ClassDefinition<'a>> {
        ClassDefinition::read(table16(self.data, 4)?).ok()
    }

    /// The mark attachment classes used by lookup flags.
    pub fn mark_attachment_classes(self) -> Option<ClassDefinition<'a>> {
        ClassDefinition::read(table16(self.data, 10)?).ok()
    }

    /// The glyphs in the requested mark filtering set.
    pub fn mark_filtering_set(self, index: u16) -> Option<Coverage<'a>> {
        if self.minor_version < 2 {
            return None;
        }
        let sets = table16(self.data, 12)?;
        if read::<u16>(sets, 0)? != 1 {
            return None;
        }
        let count = usize::from(read::<u16>(sets, 2)?);
        let offsets = Array::<u32>::new(sets, 4, count);
        let data = table(sets, offsets.get(usize::from(index))? as usize)?;
        Coverage::read(data).ok()
    }

    /// The design-space adjustment for a positioning variation index.
    pub fn variation_delta(self, outer: u16, inner: u16, location: &Location) -> Option<i32> {
        self.variation_store()?
            .compute_delta(DeltaSetIndex { outer, inner }, location.coords())
            .ok()
    }

    /// [`Self::variation_delta`] before rounding, as HarfRust adds it to an
    /// anchor.
    pub fn fractional_variation_delta(
        self,
        outer: u16,
        inner: u16,
        location: &Location,
    ) -> Option<f32> {
        let delta = self
            .variation_store()?
            .compute_fixed_delta(DeltaSetIndex { outer, inner }, location.coords())
            .ok()?;
        Some((delta as f64 / 65536.0) as f32)
    }

    fn variation_store(self) -> Option<ItemVariationStore<'a>> {
        if self.minor_version < 3 {
            return None;
        }
        let data = table(self.data, field::<u32>(self.data, 14) as usize)?;
        ItemVariationStore::read(data).ok()
    }
}

/// A glyph's index within a lookup subtable's coverage.
#[derive(Clone, Copy)]
pub struct Coverage<'a>(CoverageKind<'a>);

#[derive(Clone, Copy)]
enum CoverageKind<'a> {
    Glyphs(Array<'a, u16>),
    Ranges(Records<'a>),
}

impl<'a> Coverage<'a> {
    /// Read a coverage table from the start of its subtable bytes.
    pub fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        let format = read::<u16>(data, 0).ok_or(ReadError::OutOfBounds)?;
        let count = usize::from(read::<u16>(data, 2).ok_or(ReadError::OutOfBounds)?);
        let coverage = match format {
            1 => CoverageKind::Glyphs(Array::new(data, 4, count)),
            2 => CoverageKind::Ranges(Records::new(data, 4, count, 6)),
            _ => return Err(ReadError::UnknownFormat(format)),
        };
        Ok(Self(coverage))
    }

    /// The glyph's index, or `None` if it is outside the coverage.
    pub fn index(self, glyph: GlyphId) -> Option<u16> {
        let glyph = u16::try_from(glyph.to_u32()).ok()?;
        match self.0 {
            CoverageKind::Glyphs(glyphs) => {
                let (mut low, mut high) = (0, glyphs.len());
                while low < high {
                    let middle = low + (high - low) / 2;
                    match glyphs.get(middle)?.cmp(&glyph) {
                        std::cmp::Ordering::Less => low = middle + 1,
                        std::cmp::Ordering::Greater => high = middle,
                        std::cmp::Ordering::Equal => return u16::try_from(middle).ok(),
                    }
                }
                None
            }
            CoverageKind::Ranges(ranges) => {
                let record = range_for_glyph(ranges, glyph)?;
                let start = field::<u16>(record, 0);
                let index = field::<u16>(record, 4);
                index.checked_add(glyph - start)
            }
        }
    }
}

/// A table assigning glyphs to OpenType layout classes.
#[derive(Clone, Copy)]
pub struct ClassDefinition<'a>(ClassKind<'a>);

#[derive(Clone, Copy)]
enum ClassKind<'a> {
    Contiguous { first: u16, classes: Array<'a, u16> },
    Ranges(Records<'a>),
}

impl<'a> ClassDefinition<'a> {
    /// Read a class definition from the start of its subtable bytes.
    pub fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        let format = read::<u16>(data, 0).ok_or(ReadError::OutOfBounds)?;
        let field = |at| read::<u16>(data, at).ok_or(ReadError::OutOfBounds);
        let classes = match format {
            1 => ClassKind::Contiguous {
                first: field(2)?,
                classes: Array::new(data, 6, usize::from(field(4)?)),
            },
            2 => ClassKind::Ranges(Records::new(data, 4, usize::from(field(2)?), 6)),
            _ => return Err(ReadError::UnknownFormat(format)),
        };
        Ok(Self(classes))
    }

    /// The glyph's class. Unassigned glyphs are in class zero.
    pub fn class(self, glyph: GlyphId) -> u16 {
        let Ok(glyph) = u16::try_from(glyph.to_u32()) else {
            return 0;
        };
        match self.0 {
            ClassKind::Contiguous { first, classes } => glyph
                .checked_sub(first)
                .and_then(|index| classes.get(usize::from(index)))
                .unwrap_or_default(),
            ClassKind::Ranges(ranges) => {
                range_for_glyph(ranges, glyph).map_or(0, |record| field(record, 4))
            }
        }
    }
}

fn range_for_glyph(ranges: Records<'_>, glyph: u16) -> Option<&[u8]> {
    let (mut low, mut high) = (0, ranges.len());
    while low < high {
        let middle = low + (high - low) / 2;
        let record = ranges.get(middle)?;
        if glyph < field::<u16>(record, 0) {
            high = middle;
        } else if glyph > field::<u16>(record, 2) {
            low = middle + 1;
        } else {
            return Some(record);
        }
    }
    None
}
