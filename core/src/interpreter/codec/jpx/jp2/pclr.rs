//! The palette box (ISO/IEC 15444-1, I.5.3.4), adapted from `hayro-jpeg2000`'s `jp2::pclr`
//! module.
//!
//! The decoder returns palette indices unresolved, so it only records that a valid palette
//! is present. The box is still read completely: like upstream, a malformed palette counts as
//! absent.

use crate::interpreter::codec::jpx::error::{FormatError, Result, bail};
use crate::interpreter::codec::jpx::jp2::ImageBoxes;
use crate::interpreter::codec::jpx::reader::BitReader;

pub(crate) fn parse(boxes: &mut ImageBoxes, data: &[u8]) -> Result<()> {
    let mut reader = BitReader::new(data);
    let num_entries = reader.read_u16().ok_or(FormatError::InvalidBox)? as usize;
    let num_components = reader.read_byte().ok_or(FormatError::InvalidBox)? as usize;

    if num_entries == 0 || num_components == 0 {
        bail!(FormatError::InvalidBox);
    }

    let mut column_bit_depths = Vec::with_capacity(num_components);
    for _ in 0..num_components {
        let descriptor = reader.read_byte().ok_or(FormatError::InvalidBox)?;
        let bit_depth = (descriptor & 0x7F)
            .checked_add(1)
            .ok_or(FormatError::InvalidBox)?;
        let is_signed = (descriptor & 0x80) != 0;

        if is_signed {
            bail!(FormatError::InvalidBox);
        }

        column_bit_depths.push(bit_depth);
    }

    for _ in 0..num_entries {
        for bit_depth in &column_bit_depths {
            let num_bytes = (*bit_depth as usize).div_ceil(8).max(1);
            reader
                .read_bytes(num_bytes)
                .ok_or(FormatError::InvalidBox)?;
        }
    }

    boxes.palette = Some(PaletteBox);

    Ok(())
}

/// A valid palette box; its entries are not kept.
#[derive(Debug, Clone)]
pub(crate) struct PaletteBox;
