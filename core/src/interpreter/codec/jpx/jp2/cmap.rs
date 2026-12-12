//! The component mapping box (ISO/IEC 15444-1, I.5.3.5), adapted from `hayro-jpeg2000`'s
//! `jp2::cmap` module.
//!
//! The mapping only tells how to resolve palette indices, which the decoder leaves to the
//! PDF. The box is still validated: like upstream, a malformed box fails the whole image.

use crate::interpreter::codec::jpx::error::{FormatError, Result, bail};
use crate::interpreter::codec::jpx::reader::BitReader;

pub(crate) fn parse(data: &[u8]) -> Result<()> {
    let mut reader = BitReader::new(data);

    while !reader.at_end() {
        let _component_index = reader.read_u16().ok_or(FormatError::InvalidBox)?;
        let mapping_type = reader.read_byte().ok_or(FormatError::InvalidBox)?;
        let _palette_column = reader.read_byte().ok_or(FormatError::InvalidBox)?;

        // 0 maps a component directly, 1 through a palette column.
        if mapping_type > 1 {
            bail!(FormatError::InvalidBox);
        }
    }

    Ok(())
}
