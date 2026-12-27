//! Web fonts: WOFF 1.0 and WOFF2 files, unpacked to the font file inside.
//!
//! The files are untrusted: the size of the unpacked font is checked against
//! a limit before memory is taken for it, and offsets and lengths are checked
//! before they are used.

mod woff;
mod woff2;

#[cfg(test)]
mod tests;

use std::fmt::{self, Display, Formatter};

/// The packed formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WebFont {
    Woff,
    Woff2,
}

/// Why a web font cannot be unpacked.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UnpackError {
    /// The file breaks the rules of its format.
    Damaged,
    /// The unpacked font has this many bytes, more than the limit.
    TooLarge(u64),
}

impl WebFont {
    /// The format that the first bytes of a file name; `None` for other
    /// files, also for fonts that are not packed.
    pub(crate) fn of(data: &[u8]) -> Option<Self> {
        match data.first_chunk()? {
            b"wOFF" => Some(Self::Woff),
            b"wOF2" => Some(Self::Woff2),
            _ => None,
        }
    }

    /// The font file in `data`, which may have up to `limit` bytes.
    pub(crate) fn unpack(self, data: &[u8], limit: usize) -> Result<Vec<u8>, UnpackError> {
        let within = |size: u64| match usize::try_from(size) {
            Ok(size) if size <= limit => Ok(()),
            _ => Err(UnpackError::TooLarge(size)),
        };
        let font = match self {
            Self::Woff => {
                let file = woff::File::read(data).ok_or(UnpackError::Damaged)?;
                within(file.unpacked_size())?;
                file.unpack()
            }
            Self::Woff2 => {
                let file = woff2::File::read(data).ok_or(UnpackError::Damaged)?;
                within(file.unpacked_size())?;
                file.unpack(limit)
            }
        }
        .ok_or(UnpackError::Damaged)?;
        // Tables that WOFF2 rebuilds can have another size than the file says.
        within(font.len() as u64)?;
        Ok(font)
    }
}

impl Display for WebFont {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Woff => "WOFF",
            Self::Woff2 => "WOFF2",
        })
    }
}

/// The size of a font file with tables of these sizes.
fn font_size(tables: impl Iterator<Item = u32>) -> u64 {
    const HEADER: u64 = 12;
    const RECORD: u64 = 16;
    tables.fold(HEADER, |size, table| size + RECORD + u64::from(table))
}
