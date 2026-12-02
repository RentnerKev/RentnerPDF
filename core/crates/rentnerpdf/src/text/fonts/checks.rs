//! Checks for what krilla's older font stack cannot handle (Phase 7 review,
//! found by the `font` fuzz target), so such fonts are refused at
//! registration instead of making krilla panic while it writes the PDF:
//!
//! - read-fonts 0.41, which krilla uses through skrifa 0.44, indexes past
//!   an empty buffer when a simple glyph has no contours but point data
//!   follows its instructions;
//! - krilla divides by the units per em for the font descriptor and
//!   unwraps the result, so a value of 0 panics. OpenType allows 16 to
//!   16,384.

/// The units per em OpenType allows.
pub(super) const UNITS_PER_EM: std::ops::RangeInclusive<usize> = 16..=16_384;

/// The `unitsPerEm` of the first face's `head` table; `None` if the font
/// has no readable `head` table (other parsers report that).
pub(super) fn units_per_em(data: &[u8]) -> Option<usize> {
    let tables = tables(data)?;
    let (_, offset, length) = tables.iter().find(|(tag, ..)| tag == b"head")?;
    let head = data.get(*offset..offset.checked_add(*length)?)?;
    read_u16(head, 18)
}

/// The first face's table directory: `(tag, offset, length)` per table.
fn tables(data: &[u8]) -> Option<Vec<([u8; 4], usize, usize)>> {
    let start = if data.starts_with(b"ttcf") {
        read_u32(data, 12)?
    } else {
        0
    };
    let count = read_u16(data, start.checked_add(4)?)?;
    (0..count)
        .map(|index| {
            let record = start.checked_add(12)?.checked_add(index.checked_mul(16)?)?;
            let tag: [u8; 4] = data.get(record..record.checked_add(4)?)?.try_into().ok()?;
            Some((
                tag,
                read_u32(data, record.checked_add(8)?)?,
                read_u32(data, record.checked_add(12)?)?,
            ))
        })
        .collect()
}

fn read_u16(data: &[u8], at: usize) -> Option<usize> {
    let bytes: [u8; 2] = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(usize::from(u16::from_be_bytes(bytes)))
}

fn read_u32(data: &[u8], at: usize) -> Option<usize> {
    let bytes: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
    usize::try_from(u32::from_be_bytes(bytes)).ok()
}

/// The id of the first simple glyph without contours that has point data
/// after its instructions; `None` if there is none or the font has no
/// readable `glyf` table (other parsers report those problems).
pub(super) fn contourless_glyph_with_points(data: &[u8]) -> Option<usize> {
    let tables = tables(data)?;
    let table = |wanted: &[u8; 4]| {
        let (_, offset, length) = tables.iter().find(|(tag, ..)| tag == wanted)?;
        data.get(*offset..offset.checked_add(*length)?)
    };
    let (head, maxp, loca, glyf) = (
        table(b"head")?,
        table(b"maxp")?,
        table(b"loca")?,
        table(b"glyf")?,
    );
    let long_offsets = read_u16(head, 50)? == 1;
    let glyphs = read_u16(maxp, 4)?;
    let offset = |index: usize| {
        if long_offsets {
            read_u32(loca, index.checked_mul(4)?)
        } else {
            read_u16(loca, index.checked_mul(2)?)?.checked_mul(2)
        }
    };
    (0..glyphs).find(|&glyph| {
        let (Some(start), Some(end)) = (offset(glyph), offset(glyph + 1)) else {
            return false;
        };
        let Some(record) = glyf.get(start..end) else {
            return false;
        };
        // numberOfContours 0, then the bounding box, the instruction length
        // and the instructions; whatever follows is read as points.
        if read_u16(record, 0) != Some(0) {
            return false;
        }
        read_u16(record, 10)
            .and_then(|instructions| 12_usize.checked_add(instructions))
            .is_some_and(|points| points < record.len())
    })
}
