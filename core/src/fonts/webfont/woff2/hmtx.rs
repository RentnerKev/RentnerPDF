//! Rebuilds `hmtx`: side bearings that equal the left edge of the glyph's
//! bounding box are left out.

use crate::fonts::sfnt::read::{Array, Cursor, read};
use crate::fonts::sfnt::write::FontTables;

const NO_BEARINGS: u8 = 1;
/// The same for the glyphs after those with a width of their own.
const NO_LATER_BEARINGS: u8 = 2;

/// The table, from its WOFF2 form and the other tables of the font.
pub(super) fn unpack(data: &[u8], font: &FontTables<'_>) -> Option<Vec<u8>> {
    let widths = usize::from(read::<u16>(font.get(b"hhea")?, 34)?);
    let glyphs = usize::from(read::<u16>(font.get(b"maxp")?, 4)?);
    let later = glyphs.checked_sub(widths)?;
    let long_offsets = read::<u16>(font.get(b"head")?, 50)? != 0;
    let edges = Edges {
        glyf: font.get(b"glyf")?,
        loca: font.get(b"loca")?,
        long_offsets,
    };

    let mut cursor = Cursor::new(data);
    let form = cursor.read::<u8>()?;
    if !(1..=NO_BEARINGS | NO_LATER_BEARINGS).contains(&form) {
        return None;
    }
    let mut values = |count: usize, stored: bool| {
        let bytes = cursor.read_bytes(if stored { count * 2 } else { 0 })?;
        Some(stored.then(|| Array::<i16>::new(bytes, 0, count)))
    };
    let advances = values(widths, true)??;
    let bearings = values(widths, form & NO_BEARINGS == 0)?;
    let later_bearings = values(later, form & NO_LATER_BEARINGS == 0)?;

    let mut hmtx = Vec::with_capacity(widths * 4 + later * 2);
    for glyph in 0..glyphs {
        let (stored, index) = if glyph < widths {
            hmtx.extend(advances.get(glyph)?.to_be_bytes());
            (&bearings, glyph)
        } else {
            (&later_bearings, glyph - widths)
        };
        let bearing = match stored {
            Some(stored) => stored.get(index)?,
            None => edges.left(glyph)?,
        };
        hmtx.extend(bearing.to_be_bytes());
    }
    Some(hmtx)
}

/// The left edges of the glyphs.
struct Edges<'a> {
    glyf: &'a [u8],
    loca: &'a [u8],
    long_offsets: bool,
}

impl Edges<'_> {
    fn left(&self, glyph: usize) -> Option<i16> {
        let offset = |index: usize| {
            if self.long_offsets {
                read::<u32>(self.loca, index * 4).map(|offset| offset as usize)
            } else {
                read::<u16>(self.loca, index * 2).map(|offset| usize::from(offset) * 2)
            }
        };
        let (start, end) = (offset(glyph)?, offset(glyph + 1)?);
        if start == end {
            return Some(0);
        }
        read(self.glyf, start.checked_add(2)?)
    }
}
