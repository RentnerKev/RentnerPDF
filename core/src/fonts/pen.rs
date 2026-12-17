//! The pen that glyph outlines are drawn with.

/// Receives the path commands of a glyph outline, in font units unless the
/// caller scales them.
pub trait OutlinePen {
    /// Starts a contour at a point.
    fn move_to(&mut self, x: f32, y: f32);
    /// A line to a point.
    fn line_to(&mut self, x: f32, y: f32);
    /// A quadratic Bézier curve with one control point.
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32);
    /// A cubic Bézier curve with two control points.
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32);
    /// Closes the contour.
    fn close(&mut self);
}

/// Measures how far all points of an outline reach, including the control
/// points of its curves.
#[derive(Clone, Copy)]
pub struct VerticalBounds {
    pub bottom: f32,
    pub top: f32,
}

impl VerticalBounds {
    pub(crate) const EMPTY: Self = Self {
        bottom: f32::INFINITY,
        top: f32::NEG_INFINITY,
    };

    /// The bounds, unless nothing was drawn.
    pub(crate) fn finish(self) -> Option<Self> {
        (self.bottom.is_finite() && self.top.is_finite()).then_some(self)
    }

    fn add(&mut self, y: f32) {
        self.bottom = self.bottom.min(y);
        self.top = self.top.max(y);
    }
}

impl OutlinePen for VerticalBounds {
    fn move_to(&mut self, _: f32, y: f32) {
        self.add(y);
    }

    fn line_to(&mut self, _: f32, y: f32) {
        self.add(y);
    }

    fn quad_to(&mut self, _: f32, cy0: f32, _: f32, y: f32) {
        self.add(cy0);
        self.add(y);
    }

    fn curve_to(&mut self, _: f32, cy0: f32, _: f32, cy1: f32, _: f32, y: f32) {
        self.add(cy0);
        self.add(cy1);
        self.add(y);
    }

    fn close(&mut self) {}
}
