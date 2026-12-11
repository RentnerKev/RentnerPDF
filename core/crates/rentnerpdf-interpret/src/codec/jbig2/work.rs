//! The work limits of text regions, which keep malformed data from decoding without bound.
//!
//! The memory budget bounds what a decode holds at once, not how often a text region reuses
//! it: a few bytes of data can declare hundreds of millions of symbol instances, and every
//! instance can draw a large symbol or refine it into a fresh bitmap. Two allowances tie
//! that work to the segment: its coded data pays for the instances, and the region pays for
//! the pixels they draw and refine.

use crate::codec::jbig2::error::{Result, SymbolError, bail};

/// The most symbol instances coded data may place per byte. Coding an instance takes at
/// least a quarter bit in practice; PDFium rejects text regions by the same bound.
const MAX_INSTANCES_PER_BYTE: u64 = 32;

/// How many times over the symbol instances of a region may cover it: the pixels they draw
/// into the region and the pixels of their refined bitmaps count against this multiple of
/// its area.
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

/// The pixels the symbol instances of a region can still draw and refine.
pub(crate) struct PixelAllowance {
    remaining: u64,
}

impl PixelAllowance {
    pub(crate) fn for_region(width: u32, height: u32) -> Self {
        Self {
            remaining: area(width, height).saturating_mul(MAX_COVERAGE),
        }
    }

    /// Takes the pixels of a `width` × `height` bitmap, before it is drawn or decoded.
    pub(crate) fn take(&mut self, width: u32, height: u32) -> Result<()> {
        match self.remaining.checked_sub(area(width, height)) {
            Some(remaining) => {
                self.remaining = remaining;
                Ok(())
            }
            None => bail!(SymbolError::TooManyInstancePixels),
        }
    }
}

fn area(width: u32, height: u32) -> u64 {
    u64::from(width) * u64::from(height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::jbig2::error::DecodeError;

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
        let mut pixels = PixelAllowance::for_region(4, 2);
        pixels.take(8, 15).unwrap();
        pixels.take(4, 2).unwrap();
        assert_eq!(pixels.take(1, 1), Err(TOO_MANY_PIXELS));
        pixels.take(0, 100).unwrap();
    }

    #[test]
    fn the_largest_region_does_not_overflow() {
        let mut pixels = PixelAllowance::for_region(u32::MAX, u32::MAX);
        pixels.take(u32::MAX, u32::MAX).unwrap();
    }
}
