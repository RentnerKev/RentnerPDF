//! The script, language, feature and lookup directories shared by GSUB and
//! GPOS. Offsets are relative to the table that contains them.

use super::read::{Array, Records, field, read};
use super::{FontRef, ReadError, Tag};

mod glyphs;
pub use glyphs::{ClassDefinition, Coverage, GlyphDefinitions};

#[cfg(test)]
mod tests;

impl<'a> FontRef<'a> {
    /// The OpenType glyph substitution directory.
    pub fn gsub(&self) -> Result<Layout<'a>, ReadError> {
        Layout::read(self.expect_table(b"GSUB")?, 7)
    }

    /// The OpenType glyph positioning directory.
    pub fn gpos(&self) -> Result<Layout<'a>, ReadError> {
        Layout::read(self.expect_table(b"GPOS")?, 9)
    }
}

/// The common header and directories of a GSUB or GPOS table.
#[derive(Clone, Copy)]
pub struct Layout<'a> {
    data: &'a [u8],
    extension_type: u16,
    minor_version: u16,
}

impl<'a> Layout<'a> {
    pub(crate) fn read_gsub(data: &'a [u8]) -> Result<Self, ReadError> {
        Self::read(data, 7)
    }

    pub(crate) fn read_gpos(data: &'a [u8]) -> Result<Self, ReadError> {
        Self::read(data, 9)
    }

    fn read(data: &'a [u8], extension_type: u16) -> Result<Self, ReadError> {
        let major = read::<u16>(data, 0).ok_or(ReadError::OutOfBounds)?;
        let minor_version = read::<u16>(data, 2).ok_or(ReadError::OutOfBounds)?;
        if major != 1 {
            return Err(ReadError::UnknownFormat(major));
        }
        let header_size = if minor_version >= 1 { 14 } else { 10 };
        if data.len() < header_size {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self {
            data,
            extension_type,
            minor_version,
        })
    }

    /// Scripts in directory order.
    pub fn scripts(self) -> impl Iterator<Item = (Tag, Script<'a>)> + 'a {
        let list = table16(self.data, 4).unwrap_or_default();
        tagged_records(list, 0).iter().filter_map(move |record| {
            let (tag, script) = tagged_table(list, record)?;
            Some((tag, Script::read(script)?))
        })
    }

    /// The number of readable feature directory entries.
    pub fn feature_count(self) -> usize {
        table16(self.data, 6).map_or(0, |list| tagged_records(list, 0).len())
    }

    /// The feature at its original index in the feature list.
    pub fn feature(self, index: u16) -> Option<(Tag, Feature<'a>)> {
        let list = table16(self.data, 6)?;
        let record = tagged_records(list, 0).get(usize::from(index))?;
        let (tag, feature) = tagged_table(list, record)?;
        Some((tag, Feature::read(feature)?))
    }

    /// The number of readable lookup offsets.
    pub fn lookup_count(self) -> usize {
        self.lookup_offsets()
            .map_or(0, |(_, offsets)| offsets.len())
    }

    /// The lookup at its original index in the lookup list.
    pub fn lookup(self, index: u16) -> Option<Lookup<'a>> {
        let (list, offsets) = self.lookup_offsets()?;
        let data = table(list, usize::from(offsets.get(usize::from(index))?))?;
        Lookup::read(data, self.extension_type)
    }

    /// The feature variations table bytes, present in version 1.1 and later
    /// when the font declares an offset.
    pub fn feature_variations(self) -> Option<&'a [u8]> {
        if self.minor_version == 0 {
            return None;
        }
        table(self.data, field::<u32>(self.data, 10) as usize).filter(|data| data.len() >= 8)
    }

    fn lookup_offsets(self) -> Option<(&'a [u8], Array<'a, u16>)> {
        let list = table16(self.data, 8)?;
        let count = usize::from(read::<u16>(list, 0)?);
        Some((list, Array::new(list, 2, count)))
    }
}

/// One script's default and language-specific settings.
#[derive(Clone, Copy)]
pub struct Script<'a>(&'a [u8]);

impl<'a> Script<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        (data.len() >= 4).then_some(Self(data))
    }

    /// The script's default language system, when present.
    pub fn default_language(self) -> Option<LanguageSystem<'a>> {
        LanguageSystem::read(table16(self.0, 0)?)
    }

    /// The script's explicitly tagged language systems.
    pub fn languages(self) -> impl Iterator<Item = (Tag, LanguageSystem<'a>)> + 'a {
        tagged_records(self.0, 2).iter().filter_map(move |record| {
            let (tag, language) = tagged_table(self.0, record)?;
            Some((tag, LanguageSystem::read(language)?))
        })
    }
}

/// The required feature and optional features for one language system.
#[derive(Clone, Copy)]
pub struct LanguageSystem<'a>(&'a [u8]);

impl<'a> LanguageSystem<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        (data.len() >= 6).then_some(Self(data))
    }

    /// The required feature's index, if the font declares one.
    pub fn required_feature(self) -> Option<u16> {
        let index = field::<u16>(self.0, 2);
        (index != u16::MAX).then_some(index)
    }

    /// The optional feature indices in font order.
    pub fn feature_indices(self) -> impl Iterator<Item = u16> + 'a {
        indices(self.0, 4)
    }
}

/// The lookup indices belonging to one typographic feature.
#[derive(Clone, Copy)]
pub struct Feature<'a>(&'a [u8]);

impl<'a> Feature<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        (data.len() >= 4).then_some(Self(data))
    }

    /// The lookup indices in font order.
    pub fn lookup_indices(self) -> impl Iterator<Item = u16> + 'a {
        indices(self.0, 2)
    }
}

/// One lookup's flags and operation subtables.
#[derive(Clone, Copy)]
pub struct Lookup<'a> {
    data: &'a [u8],
    offsets: Array<'a, u16>,
    extension_type: u16,
}

impl<'a> Lookup<'a> {
    fn read(data: &'a [u8], extension_type: u16) -> Option<Self> {
        let count = usize::from(read::<u16>(data, 4)?);
        Some(Self {
            data,
            offsets: Array::new(data, 6, count),
            extension_type,
        })
    }

    /// The lookup's operation type before resolving an extension subtable.
    pub fn lookup_type(self) -> u16 {
        field(self.data, 0)
    }

    /// The raw lookup flags, including any mark attachment type.
    pub fn flags(self) -> u16 {
        field(self.data, 2)
    }

    /// The mark filtering set when requested by the lookup flags.
    pub fn mark_filtering_set(self) -> Option<u16> {
        const USE_MARK_FILTERING_SET: u16 = 0x0010;
        if self.flags() & USE_MARK_FILTERING_SET == 0 {
            return None;
        }
        let count = usize::from(field::<u16>(self.data, 4));
        read(self.data, 6 + 2 * count)
    }

    /// The number of readable subtable offsets.
    pub fn subtable_count(self) -> usize {
        self.offsets.len()
    }

    /// The operation type and bytes at a subtable's original index. An
    /// extension resolves to its underlying operation and a 32-bit offset.
    pub fn subtable(self, index: u16) -> Option<(u16, &'a [u8])> {
        let operation = self.lookup_type();
        let subtable = table(
            self.data,
            usize::from(self.offsets.get(usize::from(index))?),
        )?;
        if operation != self.extension_type {
            return Some((operation, subtable));
        }
        if read::<u16>(subtable, 0)? != 1 {
            return None;
        }
        let extended_type = read::<u16>(subtable, 2)?;
        if extended_type == self.extension_type {
            return None;
        }
        let offset = read::<u32>(subtable, 4)? as usize;
        Some((extended_type, table(subtable, offset)?))
    }
}

fn table(data: &[u8], offset: usize) -> Option<&[u8]> {
    if offset == 0 || offset >= data.len() {
        return None;
    }
    data.get(offset..)
}

fn table16(data: &[u8], at: usize) -> Option<&[u8]> {
    table(data, usize::from(read::<u16>(data, at)?))
}

fn tagged_records(data: &[u8], at: usize) -> Records<'_> {
    Records::new(data, at + 2, usize::from(field::<u16>(data, at)), 6)
}

fn tagged_table<'a>(list: &'a [u8], record: &[u8]) -> Option<(Tag, &'a [u8])> {
    let tag = Tag::new(record.get(..4)?.try_into().ok()?);
    let data = table(list, usize::from(read::<u16>(record, 4)?))?;
    Some((tag, data))
}

fn indices(data: &[u8], at: usize) -> impl Iterator<Item = u16> + '_ {
    let indices = Array::new(data, at + 2, usize::from(field::<u16>(data, at)));
    (0..indices.len()).filter_map(move |index| indices.get(index))
}
