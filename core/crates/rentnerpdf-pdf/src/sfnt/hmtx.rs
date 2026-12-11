//! The `hmtx` table: advance widths and left side bearings.

use super::read::Records;

/// The `hmtx` table.
#[derive(Clone, Copy)]
pub struct Hmtx<'a> {
    long_metrics: Records<'a>,
}

impl<'a> Hmtx<'a> {
    /// The size of a long metric: an advance width and a left side bearing.
    const LONG_METRIC: usize = 4;

    pub(super) fn read(data: &'a [u8], long_metrics: u16) -> Self {
        Self {
            long_metrics: Records::new(data, 0, usize::from(long_metrics), Self::LONG_METRIC),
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
}
