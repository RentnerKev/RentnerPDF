//! WOFF2: all tables in one Brotli stream, the glyphs and their metrics in a
//! form that packs better.

mod directory;
mod glyf;
mod hmtx;
mod numbers;

use std::borrow::Cow;

use super::UnpackError;
use crate::brotli;
use crate::fonts::sfnt::read::read;
use crate::fonts::sfnt::write::FontTables;
use directory::Directory;

/// A file with its table directory, the tables still packed.
pub(super) struct File<'a> {
    directory: Directory,
    stream: &'a [u8],
}

impl<'a> File<'a> {
    pub(super) fn read(data: &'a [u8]) -> Option<Self> {
        if read::<u32>(data, 8)? as usize != data.len() {
            return None;
        }
        let packed_size = read::<u32>(data, 20)? as usize;
        let (directory, stream) = Directory::read(data)?;
        Some(Self {
            directory,
            stream: stream.get(..packed_size)?,
        })
    }

    /// The size of the stream or of the font, whichever is larger. The
    /// stream of a collection has the tables of all its fonts.
    pub(super) fn unpacked_size(&self) -> u64 {
        let font = super::font_size(self.directory.tables().map(|table| table.size));
        font.max(self.directory.stream_size())
    }

    /// The font file, or the first font of a collection. The stream, the
    /// glyphs and the font are in memory together, with up to `limit` bytes
    /// each.
    pub(super) fn unpack(&self, limit: usize) -> Result<Vec<u8>, UnpackError> {
        let data = usize::try_from(self.directory.stream_size())
            .ok()
            .and_then(|size| brotli::decompress(self.stream, size))
            .ok_or(UnpackError::Damaged)?;
        let mut font = FontTables::default();
        let mut packed_metrics = None;
        for table in self.directory.tables() {
            if table.transformed && &table.tag == b"loca" {
                // Built with the glyphs, whose offsets it has.
                continue;
            }
            if font.contains(&table.tag) {
                return Err(UnpackError::Damaged);
            }
            let bytes = data.get(table.range.clone()).ok_or(UnpackError::Damaged)?;
            match (&table.tag, table.transformed) {
                (b"glyf", true) => {
                    let glyphs = glyf::unpack(bytes, limit)?;
                    font.add(b"glyf", glyphs.glyf).add(b"loca", glyphs.loca);
                }
                (b"hmtx", true) => packed_metrics = Some(bytes),
                (tag, _) => {
                    font.add(tag, bytes);
                }
            }
        }
        if let Some(packed) = packed_metrics {
            let metrics = hmtx::unpack(packed, &font).ok_or(UnpackError::Damaged)?;
            font.add(b"hmtx", Cow::Owned(metrics));
        }
        font.finish().ok_or(UnpackError::Damaged)
    }
}
