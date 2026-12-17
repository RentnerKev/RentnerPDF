//! The colors a shape is painted with.

/// The color of every pixel of a shape, before the coverage of the shape is applied.
pub(in crate::viewer) trait Ink {
    /// The color of all pixels, unless it depends on the position.
    fn uniform(&self) -> Option<[u8; 4]>;

    /// The color of the pixel at `x` and `y`.
    fn color(&self, x: usize, y: usize) -> [u8; 4];
}

impl Ink for [u8; 4] {
    #[inline]
    fn uniform(&self) -> Option<[u8; 4]> {
        Some(*self)
    }

    #[inline]
    fn color(&self, _x: usize, _y: usize) -> [u8; 4] {
        *self
    }
}
