//! Rectangles that are turned, as a text layer places them.

use super::{Affine, Point, Rect, Vec2};

/// A rectangle turned clockwise around its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TurnedRect {
    pub(crate) rect: Rect,
    pub(crate) degrees: f64,
}

impl TurnedRect {
    /// Where `transform` moves `rect`: exact except for a skew, which a
    /// turned rectangle cannot follow. The bottom edge of a mirrored one
    /// becomes the top edge, so its text still runs the way it reads.
    pub(crate) fn new(rect: Rect, transform: Affine) -> Self {
        let [a, b, c, d, ..] = transform.as_coeffs();
        let is_mirrored = transform.determinant() < 0.0;
        let top = if is_mirrored { rect.y1 } else { rect.y0 };
        let Point { x, y } = transform * Point::new(rect.x0, top);
        let width = Vec2::new(a, b).hypot() * rect.width();
        let height = Vec2::new(c, d).hypot() * rect.height();
        Self {
            rect: Rect::new(x, y, x + width, y + height),
            degrees: b.atan2(a).to_degrees(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The corner, the size and the angle of a rectangle 40 wide and 10 tall
    /// at (10, 20).
    fn turned(transform: Affine) -> [f64; 5] {
        let rect = Rect::new(10.0, 20.0, 50.0, 30.0);
        let TurnedRect { rect, degrees } = TurnedRect::new(rect, transform);
        [rect.x0, rect.y0, rect.width(), rect.height(), degrees]
    }

    #[test]
    fn a_rectangle_keeps_its_reading_direction() {
        let quarter = Affine::new([0.0, 1.0, -1.0, 0.0, 0.0, 0.0]);
        let cases = [
            (Affine::IDENTITY, [10.0, 20.0, 40.0, 10.0, 0.0]),
            (quarter, [-20.0, 10.0, 40.0, 10.0, 90.0]),
            (
                Affine::scale_non_uniform(2.0, 3.0),
                [20.0, 60.0, 80.0, 30.0, 0.0],
            ),
            // Mirrored at the left edge and at the top edge of the page.
            (
                Affine::scale_non_uniform(-1.0, 1.0),
                [-10.0, 30.0, 40.0, 10.0, 180.0],
            ),
            (
                Affine::scale_non_uniform(1.0, -1.0),
                [10.0, -30.0, 40.0, 10.0, 0.0],
            ),
        ];
        for (transform, expected) in cases {
            assert_eq!(turned(transform), expected, "{transform:?}");
        }
    }
}
