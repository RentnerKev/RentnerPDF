//! Checks for what the PDF output's font stack cannot handle (Phase 7 review,
//! found by the `font` fuzz target), so such fonts are refused at
//! registration instead of failing while the PDF output writes the PDF:
//!
//! - read-fonts 0.41, which the PDF output used through skrifa 0.44 before the
//!   in-tree font reader replaced them, indexed past an empty buffer when a simple
//!   glyph has no contours but point data follows its instructions. Such fonts
//!   stay refused;
//! - the PDF output divides by the units per em for the font descriptor,
//!   so a value of 0 must not reach it. OpenType allows 16 to 16,384;
//! - the in-tree subsetter (`crate::pdf::text::subset`, which replaced
//!   subsetter 0.2.6) rewrites the `name` table and fails the render on records or
//!   strings outside the table, and on a kept string's start, the record
//!   count or the storage offset beyond 16 bits. Strings that end beyond
//!   64 KiB, which overflowed subsetter 0.2.6, stay refused.

use std::collections::HashSet;

use super::GlyphColor;

/// The units per em OpenType allows.
pub(super) const UNITS_PER_EM: std::ops::RangeInclusive<usize> = 16..=16_384;

/// A checked view of the first face's OpenType table directory.
pub(super) struct TableDirectory<'a> {
    data: &'a [u8],
    records: &'a [[u8; 16]],
}

impl<'a> TableDirectory<'a> {
    pub(super) fn new(data: &'a [u8]) -> Option<Self> {
        let start = if data.starts_with(b"ttcf") {
            read_u32(data, 12)?
        } else {
            0
        };
        let count = read_u16(data, start.checked_add(4)?)?;
        let start = start.checked_add(12)?;
        let end = start.checked_add(count.checked_mul(16)?)?;
        let (records, _) = data.get(start..end)?.as_chunks();
        Some(Self { data, records })
    }

    fn record_data(&self, record: &[u8; 16]) -> Option<&'a [u8]> {
        let offset = read_u32(record, 8)?;
        let length = read_u32(record, 12)?;
        self.data.get(offset..offset.checked_add(length)?)
    }

    fn table(&self, tag: &[u8; 4]) -> Option<&'a [u8]> {
        let record = self.records.iter().find(|record| &record[..4] == tag)?;
        self.record_data(record)
    }

    /// Face preference plus eligibility for the SVG callback. The PDF output tries
    /// SVG before bitmaps, so preserve existing bitmap glyphs in mixed faces.
    pub(super) fn glyph_color(&self) -> (GlyphColor, bool) {
        let mut colr = false;
        let mut svg = false;
        for record in self.records {
            match &record[..4] {
                b"CBDT" | b"sbix" => return (GlyphColor::Supported, false),
                b"COLR" => colr = true,
                b"SVG " => svg = true,
                _ => {}
            }
        }
        let color = match (colr, svg) {
            (true, _) => GlyphColor::Supported,
            (false, true) => GlyphColor::SvgOnly,
            (false, false) => GlyphColor::None,
        };
        (color, svg)
    }

    /// The `unitsPerEm` of the first face's `head` table, if readable.
    pub(super) fn units_per_em(&self) -> Option<usize> {
        read_u16(self.table(b"head")?, 18)
    }

    /// What the subsetter cannot subset in the first face's `name` table;
    /// `None` if nothing or the font has no readable `name` table. The
    /// subsetter requires one, so such a font fails when it is first drawn.
    pub(super) fn name_table_problem(&self) -> Option<&'static str> {
        // The subsetter looks the table up through read-fonts: by binary
        // search in a sorted directory, which can land on any `name` record
        // listed twice, and otherwise on the first.
        self.records
            .iter()
            .filter(|record| &record[..4] == b"name")
            .filter_map(|record| self.record_data(record))
            .find_map(name_problem)
    }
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
pub(super) fn contourless_glyph_with_points(tables: &TableDirectory<'_>) -> Option<usize> {
    let (head, maxp, loca, glyf) = (
        tables.table(b"head")?,
        tables.table(b"maxp")?,
        tables.table(b"loca")?,
        tables.table(b"glyf")?,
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

/// The name IDs whose Unicode records the subsetter keeps; it drops all
/// other records unread.
const KEPT_NAME_IDS: [usize; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13, 14];

/// The most names the subsetter can write: it stores their storage offset
/// (a 6-byte header and 12 bytes per record) in 16 bits.
const MAX_KEPT_NAMES: usize = (0xFFFF - 6) / 12;
const _: () = assert!(MAX_KEPT_NAMES == 5_460, "the message below names it");

fn name_problem(table: &[u8]) -> Option<&'static str> {
    let Some(version) = read_u16(table, 0) else {
        return Some("is truncated");
    };
    // The subsetter copies other versions unchanged.
    if version != 0 {
        return None;
    }
    let (Some(count), Some(storage)) = (read_u16(table, 2), read_u16(table, 4)) else {
        return Some("is truncated");
    };
    let Some(records) = table.get(6..6 + count * 12) else {
        return Some("has more records than fit in it");
    };
    let Some(strings) = table.get(storage..) else {
        return Some("starts its string storage beyond its end");
    };
    let mut distinct = HashSet::new();
    let (mut names, mut distinct_bytes) = (0_usize, 0_usize);
    for record in records.as_chunks::<12>().0 {
        let field = |index: usize| {
            usize::from(u16::from_be_bytes([
                record[2 * index],
                record[2 * index + 1],
            ]))
        };
        let (platform, encoding, name_id) = (field(0), field(1), field(3));
        let unicode = platform == 0 || (platform == 3 && matches!(encoding, 0 | 1 | 10));
        if !unicode || !KEPT_NAME_IDS.contains(&name_id) {
            continue;
        }
        let (length, offset) = (field(4), field(5));
        // Subsetter 0.2.6 added these in 16 bits; the in-tree subsetter
        // does not, but such fonts stay refused.
        if offset + length > usize::from(u16::MAX) {
            return Some("has a string that ends beyond 64 KiB");
        }
        let Some(string) = strings.get(offset..offset + length) else {
            return Some("has a string outside its storage");
        };
        names += 1;
        // Equal strings are stored once.
        if distinct.insert(string) {
            distinct_bytes += length;
        }
    }
    // The subsetter writes the start of each kept string in 16 bits; a
    // bound on all of them is a little stricter than it needs.
    if distinct_bytes > usize::from(u16::MAX) {
        return Some("has more than 64 KiB of strings to keep");
    }
    (names > MAX_KEPT_NAMES).then_some("has more than 5,460 names to keep")
}
