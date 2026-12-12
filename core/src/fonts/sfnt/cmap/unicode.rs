//! Unicode character and variation mappings through the selected SFNT
//! subtables, with the same encoding precedence as the shaping engine.

use std::cmp::Ordering;
use std::ops::Range;

use super::{Cmap, CmapSubtable, EncodingRecord, PlatformId};
use crate::data::Data;
use crate::fonts::sfnt::read::{bytes, field, read};
use crate::fonts::sfnt::{FontRef, GlyphId, ReadError, Tag, mac_roman_encode};

#[cfg(test)]
mod tests;

/// Unicode mappings from an SFNT font. The selected subtable ranges are
/// cached and share the font data without copying it.
pub struct UnicodeMap {
    data: Data,
    cmap: Mappings,
    dmap: Mappings,
}

impl UnicodeMap {
    /// Select the Unicode mappings for a font or the given face of a collection.
    pub fn new(data: Data, index: u32) -> Result<Self, ReadError> {
        let font = FontRef::from_index(data.as_ref(), index)?;
        let cmap = Mappings::new(&font, Tag::new(b"cmap"));
        let dmap = Mappings::new(&font, Tag::new(b"DMAP"));
        Ok(Self { data, cmap, dmap })
    }

    /// The nonzero glyph for a Unicode character. DMAP overrides individual
    /// mappings and falls back to cmap for characters it does not map.
    pub fn map(&self, character: char) -> Option<GlyphId> {
        let data = self.data.as_ref();
        self.dmap
            .nominal(data, character)
            .or_else(|| self.cmap.nominal(data, character))
    }

    /// The nonzero glyph for a Unicode variation sequence.
    pub fn map_variant(&self, base: char, selector: char) -> Option<GlyphId> {
        let data = self.data.as_ref();
        let variant = self
            .dmap
            .variant(data, base, selector)
            .or_else(|| self.cmap.variant(data, base, selector))?;
        match variant {
            Variant::Default => self.map(base),
            Variant::Glyph(glyph) => nonzero(glyph),
        }
    }
}

#[derive(Default)]
struct Mappings {
    nominal: Option<(Range<usize>, EncodingRecord)>,
    variants: Option<Range<usize>>,
}

impl Mappings {
    fn new(font: &FontRef<'_>, tag: Tag) -> Self {
        let Some(data) = font.table_data(tag) else {
            return Self::default();
        };
        let Ok(cmap) = Cmap::read(data) else {
            return Self::default();
        };
        // The data for the table is a slice of the same font allocation.
        let start = data.as_ptr().addr() - font.data().as_ptr().addr();
        let end = start + data.len();
        let range = |offset: u32| start + offset as usize..end;
        let nominal = cmap
            .best_subtable()
            .map(|(_, record, _)| (range(record.offset), record));
        let mut narrow = None;
        let mut wide = None;
        for record in cmap.encoding_records() {
            if record.platform_id != PlatformId::Unicode || record.encoding_id != 5 {
                continue;
            }
            let Some(subtable) = subtable_data(data, record.offset) else {
                continue;
            };
            if subtable.len() >= 10 {
                match field::<u16>(subtable, 0) {
                    14 => narrow = Some(range(record.offset)),
                    15 => wide = Some(range(record.offset)),
                    _ => {}
                }
            }
        }
        Self {
            nominal,
            variants: wide.or(narrow),
        }
    }

    fn nominal(&self, data: &[u8], character: char) -> Option<GlyphId> {
        let (range, encoding) = self.nominal.as_ref()?;
        let table = CmapSubtable::read(data.get(range.clone())?).ok()?;
        let code = if encoding.is_mac_roman() && character > '\u{007f}' {
            u32::from(mac_roman_encode(character)?)
        } else {
            u32::from(character)
        };
        let lookup = |code| table.map(code).and_then(nonzero);
        lookup(code).or_else(|| {
            if encoding.is_symbol() && code <= 0xFF {
                lookup(0xF000 + code)
            } else {
                None
            }
        })
    }

    fn variant(&self, data: &[u8], base: char, selector: char) -> Option<Variant> {
        let data = data.get(self.variants.clone()?)?;
        let num_selectors = read::<u32>(data, 6)? as usize;
        let selectors = bytes(data, 10, num_selectors, 11).as_chunks::<11>().0;
        let index = selectors
            .binary_search_by_key(&u32::from(selector), |record| uint24(record, 0))
            .ok()?;
        let record = selectors.get(index)?;
        let base = u32::from(base);
        if let Some(defaults) = subtable_data(data, field(record, 3)) {
            let count = field::<u32>(defaults, 0) as usize;
            let ranges = bytes(defaults, 4, count, 4).as_chunks::<4>().0;
            if ranges
                .binary_search_by(|record| {
                    let start = uint24(record, 0);
                    if start > base {
                        Ordering::Greater
                    } else if start + u32::from(record[3]) < base {
                        Ordering::Less
                    } else {
                        Ordering::Equal
                    }
                })
                .is_ok()
            {
                return Some(Variant::Default);
            }
        }
        let overrides = subtable_data(data, field(record, 7))?;
        let glyph = if field::<u16>(data, 0) == 15 {
            uint24(override_record::<6>(overrides, base)?, 3)
        } else {
            u32::from(field::<u16>(override_record::<5>(overrides, base)?, 3))
        };
        Some(Variant::Glyph(GlyphId::new(glyph)))
    }
}

enum Variant {
    Default,
    Glyph(GlyphId),
}

fn subtable_data(data: &[u8], offset: u32) -> Option<&[u8]> {
    if offset == 0 {
        return None;
    }
    data.get(offset as usize..)
}

fn uint24(data: &[u8], at: usize) -> u32 {
    u32::from(field::<u16>(data, at)) << 8 | u32::from(field::<u8>(data, at + 2))
}

fn override_record<const SIZE: usize>(data: &[u8], code: u32) -> Option<&[u8]> {
    let count = read::<u32>(data, 0)? as usize;
    let records = bytes(data, 4, count, SIZE).as_chunks::<SIZE>().0;
    let (mut low, mut high) = (0, records.len());
    while low < high {
        let middle = low + (high - low) / 2;
        let record = records.get(middle)?;
        match uint24(record, 0).cmp(&code) {
            Ordering::Less => low = middle + 1,
            Ordering::Greater => high = middle,
            Ordering::Equal => return Some(record),
        }
    }
    None
}

fn nonzero(glyph: GlyphId) -> Option<GlyphId> {
    (glyph.to_u32() != 0).then_some(glyph)
}
