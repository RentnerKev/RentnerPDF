//! Columns that the content of a box flows in (CSS Multi-column Layout).
//!
//! 1. `sizing` lays the children of such a box out one below the other in
//!    the width of a column and takes the height of the balanced columns as
//!    that of the content.
//! 2. `paginate` fills the columns of every page like small pages, from the
//!    first to the last, and balances them where the content ends.
//! 3. A box with columns that is painted whole, because something around it
//!    never breaks, is filled once more where its content is visited.

use super::geometry::{AvailableSpace, Point};

/// The narrowest column in points, 1px as in CSS.
const MIN_COLUMN_WIDTH: f32 = 0.75;

/// `columns` with its lengths in points; one of them is set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ColumnStyle {
    pub(super) count: Option<u16>,
    pub(super) width: Option<f32>,
}

/// The columns of a sized box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct UsedColumns {
    pub(super) count: u16,
    pub(super) width: f32,
    pub(super) gap: f32,
    /// Right to left: the first column is the rightmost.
    pub(super) rtl: bool,
    /// How tall the columns are where no page ends in them.
    pub(super) height: f32,
}

impl ColumnStyle {
    /// The columns in a content box `available` points wide.
    pub(super) fn used(self, available: f32, gap: f32, rtl: bool) -> UsedColumns {
        let fitting = self.width.map(|width| {
            // Rounding must not cost a column that fits exactly.
            let columns = (available + gap) / (width.max(MIN_COLUMN_WIDTH) + gap) + 1e-4;
            columns.clamp(1.0, f32::from(u16::MAX)) as u16
        });
        let count = match (self.count, fitting) {
            (Some(count), Some(fitting)) => count.min(fitting),
            (count, fitting) => count.or(fitting).unwrap_or(1),
        }
        .max(1);
        UsedColumns {
            count,
            width: ((available + gap) / f32::from(count) - gap).max(0.0),
            gap,
            rtl,
            height: 0.0,
        }
    }

    /// The width of all columns for content that is `content` points wide
    /// on its own.
    pub(super) fn intrinsic(self, content: f32, space: AvailableSpace, gap: f32) -> f32 {
        let column = match self.width {
            Some(width) if space.is_minimum() => content.min(width),
            Some(width) => content.max(width),
            None => content,
        };
        let count = match (self.count, self.width) {
            // A single column is enough where a width is given.
            (_, Some(_)) if space.is_minimum() => 1.0,
            (count, _) => f32::from(count.unwrap_or(1)),
        };
        column * count + gap * (count - 1.0)
    }
}

impl UsedColumns {
    /// How far column `index` is to the right of the left edge of the content.
    pub(super) fn offset(&self, index: u16) -> f32 {
        let from_left = if self.rtl {
            self.count.saturating_sub(index + 1)
        } else {
            index
        };
        f32::from(from_left) * (self.width + self.gap)
    }

    /// About where content is that would be `y` below the top of the content
    /// in a single column, for boxes that keep this static position.
    pub(super) fn position(&self, y: f32) -> Point {
        let mut column = 0.0;
        if self.height > 0.0 {
            column = (y / self.height)
                .floor()
                .clamp(0.0, f32::from(self.count - 1));
        }
        Point {
            x: self.offset(column as u16),
            y: y - column * self.height,
        }
    }
}
