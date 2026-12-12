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
mod tests {
    use super::*;
    use crate::interpreter::codec::jbig2::memory::MemoryBudget;

    const TOO_MANY_INSTANCES: DecodeError = DecodeError::Symbol(SymbolError::TooManyInstances);
    const TOO_MANY_PIXELS: DecodeError = DecodeError::Symbol(SymbolError::TooManyInstancePixels);

    #[test]
    fn instances_are_paid_by_coded_data() {
        let mut instances = InstanceAllowance::for_data(&[0; 2]);
        instances.take(40).unwrap();
        instances.take(24).unwrap();
        assert_eq!(instances.take(1), Err(TOO_MANY_INSTANCES));
    }

    #[test]
    fn a_failed_take_keeps_the_allowance() {
        let mut instances = InstanceAllowance::for_data(&[0; 1]);
        assert_eq!(instances.take(u32::MAX), Err(TOO_MANY_INSTANCES));
        instances.take(32).unwrap();
    }

    #[test]
    fn empty_data_places_no_instances() {
        let mut instances = InstanceAllowance::for_data(&[]);
        instances.take(0).unwrap();
        assert_eq!(instances.take(1), Err(TOO_MANY_INSTANCES));
    }

    #[test]
    fn pixels_are_paid_by_the_region() {
        let mut pixels = PixelAllowance::for_region(4, 2, SymbolError::TooManyInstancePixels);
        pixels.take(8, 15).unwrap();
        pixels.take(4, 2).unwrap();
        assert_eq!(pixels.take(1, 1), Err(TOO_MANY_PIXELS));
        pixels.take(0, 100).unwrap();
    }

    #[test]
    fn the_largest_region_does_not_overflow() {
        let mut pixels =
            PixelAllowance::for_region(u32::MAX, u32::MAX, SymbolError::TooManyInstancePixels);
        pixels.take(u32::MAX, u32::MAX).unwrap();
    }

    #[test]
    fn only_visible_pixels_are_drawn() {
        let region = Bitmap::new(10, 5, &mut MemoryBudget::new(usize::MAX)).unwrap();
        assert_eq!(visible_size(&region, 0, 0, 4, 4), (4, 4));
        assert_eq!(visible_size(&region, 8, 3, 4, 4), (2, 2));
        assert_eq!(visible_size(&region, -2, -3, 4, 4), (2, 1));
        assert_eq!(visible_size(&region, 10, 5, 4, 4), (0, 0));
        assert_eq!(visible_size(&region, -4, 0, 4, 4), (0, 4));
        let (far, near) = (i32::MAX.into(), i32::MIN.into());
        assert_eq!(visible_size(&region, far, near, u32::MAX, u32::MAX), (0, 5));
        assert_eq!(
            visible_size(&region, i64::MAX, i64::MIN, u32::MAX, u32::MAX),
            (0, 0)
        );
    }
}
