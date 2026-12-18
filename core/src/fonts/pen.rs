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
pub struct ControlBox {
    pub x_min: f32,
    pub y_min: f32,
    pub x_max: f32,
    pub y_max: f32,
}

impl ControlBox {
    pub(crate) const EMPTY: Self = Self {
        x_min: f32::INFINITY,
        y_min: f32::INFINITY,
        x_max: f32::NEG_INFINITY,
        y_max: f32::NEG_INFINITY,
    };

    /// The box, unless nothing was drawn.
    pub(crate) fn finish(self) -> Option<Self> {
        (self.x_min.is_finite() && self.y_max.is_finite()).then_some(self)
    }

    /// Widens the box to hold the point.
    pub(crate) fn add(&mut self, x: f32, y: f32) {
        self.x_min = self.x_min.min(x);
        self.y_min = self.y_min.min(y);
        self.x_max = self.x_max.max(x);
        self.y_max = self.y_max.max(y);
    }
}

impl OutlinePen for ControlBox {
    fn move_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.add(cx0, cy0);
        self.add(x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.add(cx0, cy0);
        self.add(cx1, cy1);
        self.add(x, y);
    }

    fn close(&mut self) {}
}
