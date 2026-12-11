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
