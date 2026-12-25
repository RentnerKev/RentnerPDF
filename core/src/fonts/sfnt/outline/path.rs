//! Path commands from the points of contours.

use super::DrawError;
use crate::fonts::pen::OutlinePen;
use crate::fonts::sfnt::fixed::{F26Dot6, Point};
use crate::fonts::sfnt::glyf;

/// A point of a contour with its flags.
#[derive(Clone, Copy)]
struct ContourPoint {
    point: Point<F26Dot6>,
    flags: u8,
}

impl ContourPoint {
    fn is_on_curve(&self) -> bool {
        self.flags & glyf::ON_CURVE != 0
    }

    pub(super) fn x(&self) -> f32 {
        self.point.x.to_f32()
    }

    pub(super) fn y(&self) -> f32 {
        self.point.y.to_f32()
    }

    /// The point halfway to `other`, with the flags of `other`.
    fn midpoint(&self, other: Self) -> Self {
        Self {
            point: Point::new(
                self.point.x.midpoint(other.point.x),
                self.point.y.midpoint(other.point.y),
            ),
            flags: other.flags,
        }
    }
}

/// Draws the contours as `FT_Outline_Decompose`: a contour starts at its
/// first on-curve point (the last point, or the middle of the last and the
/// first point, when the first is off the curve), and two off-curve points
/// in a row have an on-curve point between them. All points are quadratic,
/// since the cubic flag is not read.
pub(super) fn to_path(
    points: &[Point<F26Dot6>],
    flags: &[u8],
    contours: &[u16],
    pen: &mut impl OutlinePen,
) -> Result<(), DrawError> {
    let mut start = 0;
    for (index, &end) in contours.iter().enumerate() {
        let end = usize::from(end);
        if end < start || end >= points.len() {
            return Err(DrawError::ContourOrder(index));
        }
        let contour = flags
            .get(start..=end)
            .ok_or(DrawError::ContourOrder(index))?
            .iter()
            .zip(&points[start..=end])
            .map(|(&flags, &point)| ContourPoint { point, flags });
        start = end + 1;
        draw_contour(contour, pen);
    }
    Ok(())
}

fn draw_contour(
    contour: impl ExactSizeIterator<Item = ContourPoint> + Clone,
    pen: &mut impl OutlinePen,
) {
    let mut points = contour.clone();
    let Some(first) = points.clone().next() else {
        return;
    };
    let Some(last) = points.clone().last() else {
        return;
    };
    let mut count = points.len();
    let start = if first.is_on_curve() {
        points.next();
        count -= 1;
        first
    } else if last.is_on_curve() {
        // Start at the last point, which then does not end the contour.
        count -= 1;
        last
    } else {
        last.midpoint(first)
    };
    pen.move_to(start.x(), start.y());
    let mut pending: Option<ContourPoint> = None;
    for point in points.take(count) {
        pending = emit(pending, point, pen);
    }
    if let Some(control) = pending {
        pen.quad_to(control.x(), control.y(), start.x(), start.y());
    }
    pen.close();
}

/// Draws up to `point`, after a pending off-curve point; returns the point
/// that is pending then.
fn emit(
    pending: Option<ContourPoint>,
    point: ContourPoint,
    pen: &mut impl OutlinePen,
) -> Option<ContourPoint> {
    match (pending, point.is_on_curve()) {
        (None, true) => {
            pen.line_to(point.x(), point.y());
            None
        }
        (None, false) => Some(point),
        (Some(control), true) => {
            pen.quad_to(control.x(), control.y(), point.x(), point.y());
            None
        }
        (Some(control), false) => {
            let middle = control.midpoint(point);
            pen.quad_to(control.x(), control.y(), middle.x(), middle.y());
            Some(point)
        }
    }
}
