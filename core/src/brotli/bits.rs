//! The reads that Brotli adds to those of DEFLATE.

use crate::deflate::{Bits, Invalid};

impl<'a> Bits<'a> {
    pub(super) fn flag(&mut self) -> Result<bool, Invalid> {
        Ok(self.read(1)? != 0)
    }

    /// A number of up to 32 bits.
    pub(super) fn read_long(&mut self, width: u8) -> Result<usize, Invalid> {
        let low = usize::from(self.read(width.min(16))?);
        let high = usize::from(self.read(width.saturating_sub(16))?);
        Ok(high << 16 | low)
    }

    /// A count from 1 to 256, which takes one bit for 1.
    pub(super) fn read_count(&mut self) -> Result<usize, Invalid> {
        if !self.flag()? {
            return Ok(1);
        }
        let width = self.read(3)? as u8;
        Ok((1 << width) + 1 + usize::from(self.read(width)?))
    }

    /// The next bits without consuming them, zeros past the end.
    pub(super) fn peek_padded(&mut self, width: u8) -> u16 {
        (0..=width)
            .rev()
            .find_map(|width| self.peek(width))
            .unwrap_or_default()
    }

    /// The next `length` whole bytes, after zeros up to a byte boundary.
    pub(super) fn aligned_bytes(&mut self, length: usize) -> Result<&'a [u8], Invalid> {
        self.align()?;
        let bytes = self.aligned(length);
        if bytes.len() == length {
            Ok(bytes)
        } else {
            Err(Invalid)
        }
    }
}
