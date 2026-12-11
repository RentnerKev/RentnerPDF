//! The `hmtx` table: advance widths and left side bearings.

use super::read::{Array, Records};

/// The `hmtx` table.
#[derive(Clone, Copy)]
pub struct Hmtx<'a> {
    long_metrics: Records<'a>,
    /// The left side bearings of the glyphs past the long metrics: the
    /// whole 16-bit values after the long metrics as `hhea` states them.
    side_bearings: Array<'a, i16>,
}

impl<'a> Hmtx<'a> {
    /// The size of a long metric: an advance width and a left side bearing.
    const LONG_METRIC: usize = 4;

    pub(super) fn read(data: &'a [u8], long_metrics: u16) -> Self {
        let start = usize::from(long_metrics) * Self::LONG_METRIC;
        let side_bearings = data.len().saturating_sub(start) / 2;
        Self {
            long_metrics: Records::new(data, 0, usize::from(long_metrics), Self::LONG_METRIC),
            side_bearings: Array::new(data, start, side_bearings),
        }
    }

    /// The number of long metrics: 0 if `hhea` states more than the table
    /// holds. Glyphs past them take the last advance width.
    pub fn long_metric_count(&self) -> usize {
        self.long_metrics.len()
    }

    /// The advance width of the long metric at `index`.
    pub fn advance(&self, index: usize) -> Option<u16> {
        super::read::read(self.long_metrics.get(index)?, 0)
    }

    /// The left side bearing of the long metric at `index`.
    pub fn side_bearing(&self, index: usize) -> Option<i16> {
        super::read::read(self.long_metrics.get(index)?, 2)
    }

    /// The advance width of `glyph`: that of the last long metric for a
    /// glyph past them, `None` without long metrics.
    pub(crate) fn glyph_advance(&self, glyph: u32) -> Option<u16> {
        let index = (glyph as usize).min(self.long_metrics.len().checked_sub(1)?);
        self.advance(index)
    }

    /// The left side bearing of `glyph`, from its long metric or from the
    /// side bearings after them.
    pub(crate) fn glyph_side_bearing(&self, glyph: u32) -> Option<i16> {
        let index = glyph as usize;
        self.side_bearing(index).or_else(|| {
            self.side_bearings
                .get(index.saturating_sub(self.long_metrics.len()))
        })
    }
}
