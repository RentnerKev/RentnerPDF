//! WOFF 1.0: every table is stored as it is or packed with zlib.

use std::borrow::Cow;

use crate::deflate::inflate_zlib;
use crate::fonts::sfnt::read::{Cursor, read};
use crate::fonts::sfnt::write::FontTables;

const HEADER_SIZE: usize = 44;

/// The tables of a file, still packed.
pub(super) struct File<'a> {
    tables: Vec<Table<'a>>,
}

struct Table<'a> {
    tag: [u8; 4],
    packed: &'a [u8],
    size: u32,
}

impl<'a> File<'a> {
    pub(super) fn read(data: &'a [u8]) -> Option<Self> {
        let count = read::<u16>(data, 12)?;
        let mut cursor = Cursor::new(data);
        cursor.advance(HEADER_SIZE);
        // Tables that share bytes are not allowed. A small file could else
        // take as long as a large one.
        let mut left = data.len();
        let tables = (0..count)
            .map(|_| {
                let tag = *cursor.read_bytes(4)?.first_chunk()?;
                let offset = cursor.read::<u32>()? as usize;
                let packed_size = cursor.read::<u32>()?;
                let size = cursor.read::<u32>()?;
                let _checksum = cursor.read::<u32>()?;
                let end = offset.checked_add(packed_size as usize)?;
                left = left.checked_sub(packed_size as usize)?;
                (packed_size <= size).then_some(Table {
                    tag,
                    packed: data.get(offset..end)?,
                    size,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        (!tables.is_empty()).then_some(Self { tables })
    }

    pub(super) fn unpacked_size(&self) -> u64 {
        super::font_size(self.tables.iter().map(|table| table.size))
    }

    pub(super) fn unpack(&self) -> Option<Vec<u8>> {
        let mut font = FontTables::default();
        for table in &self.tables {
            if font.contains(&table.tag) {
                return None;
            }
            font.add(&table.tag, table.unpack()?);
        }
        font.finish()
    }
}

impl<'a> Table<'a> {
    fn unpack(&self) -> Option<Cow<'a, [u8]>> {
        let size = self.size as usize;
        if self.packed.len() == size {
            return Some(Cow::Borrowed(self.packed));
        }
        let mut data = Vec::new();
        let unpacked = inflate_zlib(self.packed, |bytes| {
            // More than the table's size: stop instead of taking memory.
            if bytes.len() > size - data.len() {
                return Err(());
            }
            data.extend_from_slice(bytes);
            Ok(())
        });
        (unpacked.is_ok() && data.len() == size).then_some(Cow::Owned(data))
    }
}
