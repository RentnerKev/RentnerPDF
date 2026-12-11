//! Documents of the OpenType `SVG ` table. Bytes are returned unchanged,
//! including for gzip-compressed documents.

use super::read::read;
use super::{FontRef, GlyphId, Tag};

pub(crate) struct Svg<'a>(&'a [u8]);

impl<'a> Svg<'a> {
    pub(crate) fn new(font: &FontRef<'a>) -> Option<Self> {
        let data = font.table_data(Tag::new(b"SVG "))?;
        (data.len() >= 10).then_some(Self(data))
    }

    pub(crate) fn glyph_data(&self, glyph: GlyphId) -> Option<&'a [u8]> {
        let offset = read::<u32>(self.0, 2)? as usize;
        if offset == 0 {
            return None;
        }
        let list = self.0.get(offset..)?;
        let count = usize::from(read::<u16>(list, 0)?);
        let (records, _) = list.get(2..2 + 12 * count)?.as_chunks::<12>();
        let glyph = glyph.to_u32();
        let index = records
            .binary_search_by(|record| {
                let first = u32::from(u16::from_be_bytes([record[0], record[1]]));
                let last = u32::from(u16::from_be_bytes([record[2], record[3]]));
                if first > glyph {
                    std::cmp::Ordering::Greater
                } else if last < glyph {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .ok()?;
        let record = records.get(index)?;
        let start = read::<u32>(record, 4)? as usize;
        let size = read::<u32>(record, 8)? as usize;
        list.get(start..start.checked_add(size)?)
    }
}
