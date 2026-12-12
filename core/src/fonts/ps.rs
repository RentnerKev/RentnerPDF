//! A reader for PostScript fonts: standalone CFF, OpenType CFF and CFF2,
//! and Type 1 in PFA or PFB form.
//!
//! The reader follows fontations' `read-fonts` (its `ps` module) and the CFF
//! outlines of `skrifa`, which it replaces (#269), so that fonts read and
//! draw the same way, malformed ones included:
//! - Charstrings are evaluated as FreeType evaluates them, with its number
//!   formats, rounding and quirks, and outlines are drawn unhinted.
//! - Arithmetic on malformed values wraps as read-fonts' does in release
//!   builds, so no input panics.

mod blend;
mod cff;
mod charset;
mod charstring;
mod cursor;
mod dict;
mod encoding;
mod fd_select;
mod fixed;
mod index;
mod num;
mod outlines;
mod stack;
mod tables;
#[cfg(test)]
mod tests;
mod transform;
mod type1;

use std::fmt::{self, Display, Formatter};

pub use cff::{CffEncoding, CffFont, Subfont};
pub use charset::{Charset, CharsetIter};
pub(crate) use index::Index;
pub use outlines::CffOutlines;
pub use type1::{Type1Encoding, Type1Font};

pub use crate::fonts::sfnt::GlyphId;

/// Whether the OpenType font has a readable CFF table, before interpreting
/// its dictionaries or glyph programs.
pub(crate) fn has_cff(font: &crate::fonts::sfnt::FontRef<'_>) -> bool {
    font.table_data(crate::fonts::sfnt::Tag::new(b"CFF "))
        .is_some_and(|table| index::CffTable::read(table).is_ok())
}

/// Whether the OpenType font has a readable CFF2 header and global subroutines.
pub(crate) fn has_cff2(font: &crate::fonts::sfnt::FontRef<'_>) -> bool {
    font.table_data(crate::fonts::sfnt::Tag::new(b"CFF2"))
        .is_some_and(|table| index::cff2_header(table).is_ok())
}

/// Why a PostScript font cannot be read or a glyph cannot be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The data is not a font of the expected format.
    InvalidFontFormat,
    /// The data ends before a structure that it declares, or an index lies
    /// past the end of an array.
    OutOfBounds,
    /// A charset, encoding or FDSelect has a format the reader does not
    /// know.
    InvalidFormat(u8),
    /// An INDEX has offsets of a size other than 1 to 4 bytes.
    InvalidIndexOffsetSize(u8),
    /// An INDEX has an offset of 0; offsets start at 1.
    ZeroOffsetInIndex,
    /// More than 513 operands are on the stack.
    StackOverflow,
    /// An operator needs more operands than the stack holds.
    StackUnderflow,
    /// An operator needs an integer and the operand at this stack index is
    /// a real number.
    ExpectedI32StackEntry(usize),
    /// A number has an invalid encoding.
    InvalidNumber,
    /// Subroutine calls or accented characters nest too deeply.
    CharstringNestingDepthLimitExceeded,
    /// A glyph takes too many charstring steps, including subroutine calls.
    CharstringWorkLimitExceeded,
    /// A Type 1 charstring calls a global subroutine, which Type 1 fonts
    /// lack.
    MissingSubroutines,
    /// A CFF2 operator (`blend` or `vsindex`) is used without a variation
    /// store.
    MissingBlendState,
    /// A CFF2 operator selects variation data that the font does not provide.
    InvalidVariationStoreIndex(u16),
    /// A CID-keyed font lacks its Font DICT INDEX.
    MissingFdArray,
    /// A Font DICT lacks its Private DICT.
    MissingPrivateDict,
    /// The font lacks charstrings.
    MissingCharstrings,
    /// An accented character needs the charset, which is unreadable.
    MissingCharset,
    /// An accented character refers to a character code that maps to no
    /// glyph.
    InvalidSeacCode(i32),
    /// A multiple master blend of a Type 1 charstring has the wrong number
    /// of arguments.
    InvalidBlendArguments,
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFontFormat => f.write_str("not a valid PostScript font"),
            Self::OutOfBounds => f.write_str("the font data ends early"),
            Self::InvalidFormat(format) => write!(f, "unknown format {format}"),
            Self::InvalidIndexOffsetSize(size) => write!(f, "invalid INDEX offset size {size}"),
            Self::ZeroOffsetInIndex => f.write_str("an INDEX offset is 0"),
            Self::StackOverflow => f.write_str("operand stack overflow"),
            Self::StackUnderflow => f.write_str("operand stack underflow"),
            Self::ExpectedI32StackEntry(index) => {
                write!(f, "expected an integer at stack index {index}")
            }
            Self::InvalidNumber => f.write_str("invalid number encoding"),
            Self::CharstringNestingDepthLimitExceeded => {
                f.write_str("charstring subroutines nest too deeply")
            }
            Self::CharstringWorkLimitExceeded => f.write_str("charstring work limit exceeded"),
            Self::MissingSubroutines => f.write_str("the font has no global subroutines"),
            Self::MissingBlendState => f.write_str("the charstring has no variation store"),
            Self::InvalidVariationStoreIndex(index) => {
                write!(f, "invalid CFF2 variation store index {index}")
            }
            Self::MissingFdArray => f.write_str("a CID-keyed font lacks its FDArray"),
            Self::MissingPrivateDict => f.write_str("a Font DICT lacks its Private DICT"),
            Self::MissingCharstrings => f.write_str("the font has no charstrings"),
            Self::MissingCharset => f.write_str("the font has no readable charset"),
            Self::InvalidSeacCode(code) => write!(f, "invalid accent or base code {code}"),
            Self::InvalidBlendArguments => {
                f.write_str("wrong number of multiple master blend arguments")
            }
        }
    }
}

impl std::error::Error for Error {}

/// A string identifier: an index into the standard strings and then the
/// String INDEX of a CFF font.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sid(u16);

impl Sid {
    /// The identifier `raw`.
    pub const fn new(raw: u16) -> Self {
        Self(raw)
    }

    /// The identifier as a number; for a CID-keyed font's charset, the CID.
    pub const fn to_u16(self) -> u16 {
        self.0
    }

    /// The standard string, or the index into the String INDEX.
    fn resolve_standard(self) -> Result<&'static str, usize> {
        let index = usize::from(self.0);
        tables::STANDARD_STRINGS
            .get(index)
            .copied()
            .ok_or_else(|| index - tables::STANDARD_STRINGS.len())
    }
}
