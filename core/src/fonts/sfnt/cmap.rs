//! The `cmap` table: the mapping from character codes to glyphs.

mod unicode;

pub use unicode::UnicodeMap;

use super::read::{Array, Records, field, read};
use super::{GlyphId, ReadError};

/// The `cmap` table.
#[derive(Clone, Copy)]
pub struct Cmap<'a> {
    data: &'a [u8],
    records: Records<'a>,
}

/// A platform of `cmap` encoding records and `name` records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformId {
    /// Platform 0: Unicode.
    Unicode,
    /// Platform 1: Macintosh.
    Macintosh,
    /// Platform 2: the deprecated ISO platform.
    Iso,
    /// Platform 3: Windows.
    Windows,
    /// Platform 4: custom encodings.
    Custom,
    /// Any other platform ID.
    Unknown(u16),
}

impl From<u16> for PlatformId {
    fn from(id: u16) -> Self {
        match id {
            0 => Self::Unicode,
            1 => Self::Macintosh,
            2 => Self::Iso,
            3 => Self::Windows,
            4 => Self::Custom,
            id => Self::Unknown(id),
        }
    }
}

/// The Windows symbol encoding, whose codes start at U+F000.
const WINDOWS_SYMBOL: u16 = 0;
const WINDOWS_UNICODE_BMP: u16 = 1;
const WINDOWS_UNICODE_FULL: u16 = 10;
const UNICODE_1_0: u16 = 0;
const UNICODE_1_1: u16 = 1;
const UNICODE_ISO: u16 = 2;
const UNICODE_2_0_BMP: u16 = 3;
const UNICODE_2_0_FULL: u16 = 4;
const UNICODE_FULL: u16 = 6;

impl<'a> Cmap<'a> {
    /// The size of the header.
    const SIZE: usize = 4;
    /// The size of an encoding record.
    const RECORD: usize = 8;

    pub(super) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        let count: u16 = field(data, 2);
        Ok(Self {
            data,
            records: Records::new(data, Self::SIZE, usize::from(count), Self::RECORD),
        })
    }

    /// The encoding records, in table order.
    pub fn encoding_records(self) -> impl Iterator<Item = EncodingRecord> + 'a {
        self.records.iter().map(|record| EncodingRecord {
            platform_id: PlatformId::from(field::<u16>(record, 0)),
            encoding_id: field(record, 2),
            offset: field(record, 4),
        })
    }

    /// The subtable of `record`. Formats 0, 4, 6, 10, 12 and 13 map
    /// characters; others, such as the variation sequences of format 14, are
    /// [`ReadError::UnknownFormat`].
    pub fn subtable(&self, record: &EncodingRecord) -> Result<CmapSubtable<'a>, ReadError> {
        if record.offset == 0 {
            return Err(ReadError::NullOffset);
        }
        let data = self
            .data
            .get(record.offset as usize..)
            .ok_or(ReadError::OutOfBounds)?;
        CmapSubtable::read(data)
    }

    /// The most comprehensive subtable that maps characters, with the index
    /// and the encoding record it belongs to. Like HarfBuzz, a Windows symbol
    /// subtable comes first, then the 32-bit Unicode ones, the 16-bit ones,
    /// and Mac Roman last.
    pub fn best_subtable(&self) -> Option<(u16, EncodingRecord, CmapSubtable<'a>)> {
        use PlatformId::{Macintosh, Unicode, Windows};
        [
            (Windows, WINDOWS_SYMBOL),
            (Windows, WINDOWS_UNICODE_FULL),
            (Unicode, UNICODE_FULL),
            (Unicode, UNICODE_2_0_FULL),
            (Windows, WINDOWS_UNICODE_BMP),
            (Unicode, UNICODE_2_0_BMP),
            (Unicode, UNICODE_ISO),
            (Unicode, UNICODE_1_1),
            (Unicode, UNICODE_1_0),
            (Macintosh, 0),
        ]
        .into_iter()
        .find_map(|(platform, encoding)| {
            self.encoding_records()
                .enumerate()
                .filter(|(_, record)| {
                    record.platform_id == platform && record.encoding_id == encoding
                })
                .find_map(|(index, record)| {
                    let subtable = self.subtable(&record).ok()?;
                    Some((u16::try_from(index).ok()?, record, subtable))
                })
        })
    }
}

/// An encoding record of the `cmap` table: a platform, an encoding and
/// the offset of their subtable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodingRecord {
    /// The platform.
    pub platform_id: PlatformId,
    /// The platform-specific encoding.
    pub encoding_id: u16,
    offset: u32,
}

impl EncodingRecord {
    /// Whether the subtable uses the Windows symbol encoding.
    pub fn is_symbol(&self) -> bool {
        self.platform_id == PlatformId::Windows && self.encoding_id == WINDOWS_SYMBOL
    }

    /// Whether the subtable uses the Mac Roman encoding.
    pub fn is_mac_roman(&self) -> bool {
        self.platform_id == PlatformId::Macintosh && self.encoding_id == 0
    }
}

/// A `cmap` subtable that maps character codes to glyphs.
#[derive(Clone, Copy)]
pub struct CmapSubtable<'a> {
    format: u16,
    lookup: Lookup<'a>,
}

#[derive(Clone, Copy)]
enum Lookup<'a> {
    /// Format 0: a glyph byte for each of the codes 0 to 255.
    Bytes(&'a [u8]),
    /// Format 4: segments of 16-bit codes.
    Segments {
        count: usize,
        end_codes: Array<'a, u16>,
        start_codes: Array<'a, u16>,
        deltas: Array<'a, i16>,
        range_offsets: Array<'a, u16>,
        glyphs: Array<'a, u16>,
    },
    /// Formats 6 and 10: a glyph for each code of one range.
    Trimmed { first: u32, glyphs: Array<'a, u16> },
    /// Formats 12 and 13: groups of codes, mapped to consecutive glyphs or,
    /// with `constant`, all to the same glyph.
    Groups { groups: Records<'a>, constant: bool },
}

impl<'a> CmapSubtable<'a> {
    /// The size of a group of formats 12 and 13.
    const GROUP: usize = 12;

    fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        let format: u16 = read(data, 0).ok_or(ReadError::OutOfBounds)?;
        let min_size = match format {
            0 => 262,
            4 => 16,
            6 => 10,
            10 => 20,
            12 | 13 => 16,
            format => return Err(ReadError::UnknownFormat(format)),
        };
        if data.len() < min_size {
            return Err(ReadError::OutOfBounds);
        }
        let lookup = match format {
            0 => Lookup::Bytes(data.get(6..262).unwrap_or_default()),
            4 => {
                let segments = usize::from(field::<u16>(data, 6) / 2);
                let start_codes = 16 + 2 * segments;
                let deltas = start_codes + 2 * segments;
                let range_offsets = deltas + 2 * segments;
                let glyphs = range_offsets + 2 * segments;
                Lookup::Segments {
                    count: segments,
                    end_codes: Array::new(data, 14, segments),
                    start_codes: Array::new(data, start_codes, segments),
                    deltas: Array::new(data, deltas, segments),
                    range_offsets: Array::new(data, range_offsets, segments),
                    // The glyph array runs to the end of the `cmap` table.
                    glyphs: Array::new(data, glyphs, data.len().saturating_sub(glyphs) / 2),
                }
            }
            6 => Lookup::Trimmed {
                first: u32::from(field::<u16>(data, 6)),
                glyphs: Array::new(data, 10, usize::from(field::<u16>(data, 8))),
            },
            10 => Lookup::Trimmed {
                first: field(data, 12),
                glyphs: Array::new(data, 20, field::<u32>(data, 16) as usize),
            },
            _ => Lookup::Groups {
                groups: Records::new(data, 16, field::<u32>(data, 12) as usize, Self::GROUP),
                constant: format == 13,
            },
        };
        Ok(Self { format, lookup })
    }

    /// The subtable format.
    pub fn format(&self) -> u16 {
        self.format
    }

    /// The glyph that the subtable maps `code` to, as the font states it:
    /// glyph 0 and glyphs past the font's glyph count are not filtered out.
    pub fn map(&self, code: u32) -> Option<GlyphId> {
        let glyph = match self.lookup {
            Lookup::Bytes(glyphs) => u32::from(*glyphs.get(code as usize)?),
            Lookup::Segments {
                count,
                end_codes,
                start_codes,
                deltas,
                range_offsets,
                glyphs,
            } => {
                let code = u16::try_from(code).ok()?;
                let (mut low, mut high) = (0, count);
                let segment = loop {
                    if low >= high {
                        return None;
                    }
                    let middle = (low + high) / 2;
                    if code < start_codes.get(middle)? {
                        high = middle;
                    } else if code > end_codes.get(middle)? {
                        low = middle + 1;
                    } else {
                        break middle;
                    }
                };
                let start = start_codes.get(segment)?;
                let delta = i32::from(deltas.get(segment)?);
                let range_offset = usize::from(range_offsets.get(segment)?);
                if range_offset == 0 {
                    // Deltas are modulo 65536.
                    u32::from((i32::from(code) + delta) as u16)
                } else {
                    // The offset counts from the segment's own entry in the
                    // range offsets to the glyph in the glyph array.
                    let index = (range_offset / 2 + usize::from(code - start))
                        .saturating_sub(range_offsets.len() - segment);
                    let glyph = glyphs.get(index)?;
                    if glyph == 0 {
                        return None;
                    }
                    u32::from((i32::from(glyph) + delta) as u16)
                }
            }
            Lookup::Trimmed { first, glyphs } => {
                u32::from(glyphs.get(code.checked_sub(first)? as usize)?)
            }
            Lookup::Groups { groups, constant } => {
                let (mut low, mut high) = (0, groups.len());
                loop {
                    if low >= high {
                        return None;
                    }
                    let middle = (low + high) / 2;
                    let group = groups.get(middle)?;
                    let start: u32 = field(group, 0);
                    let end: u32 = field(group, 4);
                    let glyph: u32 = field(group, 8);
                    if code < start {
                        high = middle;
                    } else if code > end {
                        low = middle + 1;
                    } else if constant {
                        break glyph;
                    } else {
                        break glyph.wrapping_add(code.wrapping_sub(start));
                    }
                }
            }
        };
        Some(GlyphId::new(glyph))
    }
}

/// Pre-parsed byte offsets of a [`CmapSubtable`] inside its backing font buffer,
/// avoiding subtable header parsing on every character lookup.
#[derive(Clone, Copy)]
pub(super) enum SubtableOffsets {
    Bytes {
        start: usize,
        end: usize,
    },
    Segments {
        end: usize,
        count: usize,
        end_codes: usize,
        start_codes: usize,
        deltas: usize,
        range_offsets: usize,
        glyphs: usize,
        glyph_count: usize,
    },
    Trimmed {
        end: usize,
        first: u32,
        glyphs: usize,
        count: usize,
    },
    Groups {
        end: usize,
        groups: usize,
        count: usize,
        constant: bool,
    },
}

impl SubtableOffsets {
    pub(super) fn read(data: &[u8], range: std::ops::Range<usize>) -> Option<Self> {
        let sub = data.get(range.clone())?;
        let base = range.start;
        let end = range.end;
        let format: u16 = read(sub, 0)?;
        let min_size = match format {
            0 => 262,
            4 => 16,
            6 => 10,
            10 => 20,
            12 | 13 => 16,
            _ => return None,
        };
        if sub.len() < min_size {
            return None;
        }
        Some(match format {
            0 => Self::Bytes {
                start: base + 6,
                end: (base + 262).min(end),
            },
            4 => {
                let count = usize::from(field::<u16>(sub, 6) / 2);
                let start_codes = 16 + 2 * count;
                let deltas = start_codes + 2 * count;
                let range_offsets = deltas + 2 * count;
                let glyphs = range_offsets + 2 * count;
                Self::Segments {
                    end,
                    count,
                    end_codes: base + 14,
                    start_codes: base + start_codes,
                    deltas: base + deltas,
                    range_offsets: base + range_offsets,
                    glyphs: base + glyphs,
                    glyph_count: sub.len().saturating_sub(glyphs) / 2,
                }
            }
            6 => Self::Trimmed {
                end,
                first: u32::from(field::<u16>(sub, 6)),
                glyphs: base + 10,
                count: usize::from(field::<u16>(sub, 8)),
            },
            10 => Self::Trimmed {
                end,
                first: field(sub, 12),
                glyphs: base + 20,
                count: field::<u32>(sub, 16) as usize,
            },
            _ => Self::Groups {
                end,
                groups: base + 16,
                count: field::<u32>(sub, 12) as usize,
                constant: format == 13,
            },
        })
    }

    #[inline]
    pub(super) fn map(self, data: &[u8], code: u32) -> Option<GlyphId> {
        let lookup = match self {
            Self::Bytes { start, end } => Lookup::Bytes(data.get(start..end)?),
            Self::Segments {
                end,
                count,
                end_codes,
                start_codes,
                deltas,
                range_offsets,
                glyphs,
                glyph_count,
            } => {
                let data = data.get(..end)?;
                Lookup::Segments {
                    count,
                    end_codes: Array::new(data, end_codes, count),
                    start_codes: Array::new(data, start_codes, count),
                    deltas: Array::new(data, deltas, count),
                    range_offsets: Array::new(data, range_offsets, count),
                    glyphs: Array::new(data, glyphs, glyph_count),
                }
            }
            Self::Trimmed {
                end,
                first,
                glyphs,
                count,
            } => {
                let data = data.get(..end)?;
                Lookup::Trimmed {
                    first,
                    glyphs: Array::new(data, glyphs, count),
                }
            }
            Self::Groups {
                end,
                groups,
                count,
                constant,
            } => {
                let data = data.get(..end)?;
                Lookup::Groups {
                    groups: Records::new(data, groups, count, CmapSubtable::GROUP),
                    constant,
                }
            }
        };
        CmapSubtable { format: 0, lookup }.map(code)
    }
}
