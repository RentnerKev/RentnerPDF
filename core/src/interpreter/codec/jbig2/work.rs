//! The work limits of text and halftone regions, which keep malformed data from decoding
//! without bound.
//!
//! The memory budget bounds what a decode holds at once, not how often a region reuses it:
//! a few bytes of data can declare hundreds of millions of symbol instances, every instance
//! can draw a large symbol or refine it into a fresh bitmap, and a halftone grid can place
//! a pattern trillions of times. Two allowances tie that work to the segment: its coded
//! data pays for the instances, and the region pays for the pixels they draw and refine,
//! and for the cells of a halftone grid and the patterns drawn into them.
//!
//! Generic regions and the bitmaps they code need neither: their area bounds the decoded
//! pixels, and the arithmetic decoder bounds the work past the end of their data.

use crate::interpreter::codec::jbig2::bitmap::Bitmap;
use crate::interpreter::codec::jbig2::error::{DecodeError, Result, SymbolError, bail};

/// The most symbol instances coded data may place per byte. Coding an instance takes at
/// least a quarter bit in practice; PDFium rejects text regions by the same bound.
const MAX_INSTANCES_PER_BYTE: u64 = 32;

/// How many times over the work of a region may cover it: the pixels drawn into the region,
/// the pixels of refined symbol bitmaps and the cells of a halftone grid count against this
/// multiple of its area. Valid regions stay near one cover.
const MAX_COVERAGE: u64 = 16;

/// The symbol instances the coded data of a segment can still place.
pub(crate) struct InstanceAllowance {
    remaining: u64,
}

impl InstanceAllowance {
    pub(crate) fn for_data(data: &[u8]) -> Self {
        Self {
            remaining: (data.len() as u64).saturating_mul(MAX_INSTANCES_PER_BYTE),
        }
    }

    /// Takes the instances of a region, before any of them is decoded.
    pub(crate) fn take(&mut self, instances: u32) -> Result<()> {
        match self.remaining.checked_sub(u64::from(instances)) {
            Some(remaining) => {
                self.remaining = remaining;
                Ok(())
            }
            None => bail!(SymbolError::TooManyInstances),
        }
    }
}

/// The pixels a region can still pay for, and the error once it cannot.
pub(crate) struct PixelAllowance {
    remaining: u64,
    exceeded: DecodeError,
}

impl PixelAllowance {
    pub(crate) fn for_region(width: u32, height: u32, exceeded: impl Into<DecodeError>) -> Self {
        Self {
            remaining: area(width, height).saturating_mul(MAX_COVERAGE),
            exceeded: exceeded.into(),
        }
    }

    /// Takes the pixels of a `width` × `height` bitmap, before it is drawn or decoded.
    pub(crate) fn take(&mut self, width: u32, height: u32) -> Result<()> {
        match self.remaining.checked_sub(area(width, height)) {
            Some(remaining) => {
                self.remaining = remaining;
                Ok(())
            }
            None => Err(self.exceeded),
        }
    }

    /// Takes the pixels of a `width` × `height` bitmap drawn at (`x`, `y`) that land in
    /// `region`.
    pub(crate) fn take_visible(
        &mut self,
        region: &Bitmap,
        x: i64,
        y: i64,
        width: u32,
        height: u32,
    ) -> Result<()> {
        let (width, height) = visible_size(region, x, y, width, height);
        self.take(width, height)
    }
}

fn area(width: u32, height: u32) -> u64 {
    u64::from(width) * u64::from(height)
}

// The size of the part of a `width` × `height` bitmap drawn at (x, y) that lands in `region`.
fn visible_size(region: &Bitmap, x: i64, y: i64, width: u32, height: u32) -> (u32, u32) {
    let span = |start: i64, length: u32, limit: u32| {
        let end = start
            .saturating_add(i64::from(length))
            .min(i64::from(limit));
        let visible = end.saturating_sub(start.max(0)).max(0);
        u32::try_from(visible).unwrap_or(limit)
    };

    (span(x, width, region.width), span(y, height, region.height))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
