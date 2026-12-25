//! The pixels of a layer and rectangles of them.

use std::ops::Range;

use crate::geometry::Rect;
use crate::viewer::Error;

#[derive(Clone, Copy)]
pub(super) struct PixelRect {
    pub(super) x0: usize,
    pub(super) y0: usize,
    pub(super) x1: usize,
    pub(super) y1: usize,
}

impl PixelRect {
    pub(super) fn full(size: (usize, usize)) -> Self {
        Self {
            x0: 0,
            y0: 0,
            x1: size.0,
            y1: size.1,
        }
    }

    pub(super) fn from_rect(rect: Rect, size: (usize, usize)) -> Self {
        let x0 = (rect.x0.floor() as usize).min(size.0);
        let x1 = (rect.x1.ceil() as usize).min(size.0);
        let y0 = (rect.y0.floor() as usize).min(size.1);
        let y1 = (rect.y1.ceil() as usize).min(size.1);
        if x0 >= x1 || y0 >= y1 {
            Self {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            }
        } else {
            Self { x0, y0, x1, y1 }
        }
    }

    pub(super) fn intersect(self, other: Self) -> Self {
        let x0 = self.x0.max(other.x0);
        let y0 = self.y0.max(other.y0);
        let x1 = self.x1.min(other.x1);
        let y1 = self.y1.min(other.y1);
        if x0 >= x1 || y0 >= y1 {
            Self {
                x0: 0,
                y0: 0,
                x1: 0,
                y1: 0,
            }
        } else {
            Self { x0, y0, x1, y1 }
        }
    }

    pub(super) fn is_empty(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    pub(super) fn contains(self, other: Self) -> bool {
        self.intersect(other).pixels() == other.pixels()
    }

    pub(super) fn contains_pixel(self, x: usize, y: usize) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }

    pub(super) fn rect(self) -> Rect {
        Rect::new(
            self.x0 as f64,
            self.y0 as f64,
            self.x1 as f64,
            self.y1 as f64,
        )
    }

    pub(super) fn width(self) -> usize {
        self.x1.saturating_sub(self.x0)
    }

    pub(super) fn height(self) -> usize {
        self.y1.saturating_sub(self.y0)
    }

    pub(super) fn pixels(self) -> usize {
        self.width().saturating_mul(self.height())
    }

    pub(super) fn x_range(self) -> Range<usize> {
        self.x0..self.x1
    }

    pub(super) fn y_range(self) -> Range<usize> {
        self.y0..self.y1
    }
}

pub(super) struct Layer {
    pub(super) bbox: PixelRect,
    pub(super) data: Vec<[u8; 4]>,
    /// Whether blended objects only see the objects on this layer.
    pub(super) isolated: bool,
}

impl Layer {
    pub(super) fn bytes(&self) -> usize {
        self.data.len().saturating_mul(4)
    }

    /// The pixel at `x` and `y`, which is transparent outside the layer.
    #[inline]
    pub(super) fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        if !self.bbox.contains_pixel(x, y) {
            return [0; 4];
        }
        self.data[(y - self.bbox.y0) * self.bbox.width() + (x - self.bbox.x0)]
    }

    /// The pixels of a row. The layer contains all of them.
    pub(super) fn row(&self, y: usize, columns: Range<usize>) -> &[[u8; 4]] {
        let start = (y - self.bbox.y0) * self.bbox.width();
        &self.data[start + columns.start - self.bbox.x0..start + columns.end - self.bbox.x0]
    }

    #[inline(always)]
    pub(super) fn row_mut(&mut self, y: usize, columns: Range<usize>) -> &mut [[u8; 4]] {
        let start = (y - self.bbox.y0) * self.bbox.width();
        &mut self.data[start + columns.start - self.bbox.x0..start + columns.end - self.bbox.x0]
    }

    #[inline]
    pub(super) fn pixel_mut(&mut self, x: usize, y: usize) -> &mut [u8; 4] {
        let stride = self.bbox.width();
        &mut self.data[(y - self.bbox.y0) * stride + (x - self.bbox.x0)]
    }
}

pub(super) fn try_vec<T: Copy>(len: usize, value: T) -> Result<Vec<T>, Error> {
    // Copying blocks is faster than writing each value, above all in WASM.
    const BLOCK: usize = 4096;
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(len).map_err(|_| Error::Limit)?;
    buffer.resize(len.min(BLOCK), value);
    while buffer.len() < len {
        buffer.extend_from_within(..BLOCK.min(len - buffer.len()));
    }
    Ok(buffer)
}
