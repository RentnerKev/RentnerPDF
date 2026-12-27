//! The table directory of a WOFF2 file.

use std::ops::Range;

use super::numbers::{base_128, short};
use crate::fonts::sfnt::read::{Cursor, read};

const HEADER_SIZE: usize = 48;

/// The tags that the directory stores as an index, four bytes each.
const KNOWN_TAGS: &[[u8; 4]] = b"\
    cmapheadhheahmtxmaxpnameOS/2postcvt fpgmglyflocaprepCFF VORGEBDT\
    EBLCgasphdmxkernLTSHPCLTVDMXvheavmtxBASEGDEFGPOSGSUBEBSCJSTFMATH\
    CBDTCBLCCOLRCPALSVG sbixacntavarbdatblocbslncvarfdscfeatfmtxfvar\
    gvarhstyjustlcarmortmorxopbdproptrakZapfSilfGlatGlocFeatSill"
    .as_chunks()
    .0;

/// The index that says that the tag follows.
const OWN_TAG: u8 = 63;

/// A table in the unpacked stream.
pub(super) struct Table {
    pub(super) tag: [u8; 4],
    /// The size in the font file.
    pub(super) size: u32,
    /// Whether the table is stored in its WOFF2 form.
    pub(super) transformed: bool,
    pub(super) range: Range<usize>,
}

pub(super) struct Directory {
    tables: Vec<Table>,
    /// The tables of the first font of a collection.
    first_font: Option<Vec<u16>>,
    stream_size: u64,
}

impl Directory {
    /// The directory of a file and the bytes after it.
    pub(super) fn read(data: &[u8]) -> Option<(Self, &[u8])> {
        let count = read::<u16>(data, 12)?;
        let mut cursor = Cursor::new(data);
        cursor.advance(HEADER_SIZE);
        let mut stream_size = 0_u64;
        let tables = (0..count)
            .map(|_| Table::read(&mut cursor, &mut stream_size))
            .collect::<Option<Vec<_>>>()?;
        let first_font = if data.get(4..8)? == b"ttcf" {
            Some(first_font(&mut cursor, count)?)
        } else {
            None
        };
        let directory = Self {
            tables,
            first_font,
            stream_size,
        };
        let complete = directory.tables().next().is_some() && directory.glyphs_have_offsets();
        complete.then_some((directory, cursor.rest()?))
    }

    /// The tables of the font, or of the first font of a collection.
    pub(super) fn tables(&self) -> impl Iterator<Item = &Table> {
        let all = match self.first_font {
            Some(_) => &[],
            None => self.tables.as_slice(),
        };
        let first = self.first_font.iter().flatten();
        all.iter()
            .chain(first.filter_map(|&index| self.tables.get(usize::from(index))))
    }

    /// The size of the unpacked stream, which has the tables of all fonts.
    pub(super) fn stream_size(&self) -> u64 {
        self.stream_size
    }

    /// Whether `glyf` and `loca` are both there or both missing, in the same
    /// form.
    fn glyphs_have_offsets(&self) -> bool {
        let form = |tag| {
            self.tables()
                .find(|table| &table.tag == tag)
                .map(|table| table.transformed)
        };
        form(b"glyf") == form(b"loca")
    }
}

impl Table {
    /// The next entry, whose data starts at `position` in the stream.
    fn read(cursor: &mut Cursor<'_>, position: &mut u64) -> Option<Self> {
        let flags = cursor.read::<u8>()?;
        let tag = match flags & 0x3f {
            OWN_TAG => *cursor.read_bytes(4)?.first_chunk()?,
            index => *KNOWN_TAGS.get(usize::from(index))?,
        };
        let size = base_128(cursor)?;
        let transformed = match (&tag, flags >> 6) {
            (b"glyf" | b"loca", 0) | (b"hmtx", 1) => true,
            (b"glyf" | b"loca", 3) => false,
            (b"glyf" | b"loca", _) => return None,
            (_, 0) => false,
            _ => return None,
        };
        let stored = if transformed { base_128(cursor)? } else { size };
        if &tag == b"loca" && transformed && stored != 0 {
            return None;
        }
        let start = usize::try_from(*position).ok()?;
        *position += u64::from(stored);
        Some(Self {
            tag,
            size,
            transformed,
            range: start..usize::try_from(*position).ok()?,
        })
    }
}

/// The table indices of the first font of a collection with `tables` tables.
fn first_font(cursor: &mut Cursor<'_>, tables: u16) -> Option<Vec<u16>> {
    let _version = cursor.read::<u32>()?;
    let fonts = short(cursor)?;
    let mut first = None;
    for _ in 0..fonts {
        let count = short(cursor)?;
        let _flavor = cursor.read::<u32>()?;
        let indices = (0..count)
            .map(|_| short(cursor).filter(|&index| index < tables))
            .collect::<Option<Vec<_>>>()?;
        first.get_or_insert(indices);
    }
    first
}
