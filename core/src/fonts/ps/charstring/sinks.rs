//! What receives the path commands of a charstring.

use super::CommandSink;
use crate::fonts::pen::OutlinePen;
use crate::fonts::ps::fixed::{Fixed, Matrix};
use crate::fonts::ps::transform::Transform;

/// 1/64 in 16.16.
const ONE_OVER_64: Fixed = Fixed::from_bits(0x400);

/// Applies a font matrix and a scale to the path, with FreeType's rounding.
pub(crate) struct TransformSink<'a, S> {
    inner: &'a mut S,
    matrix: Option<Matrix>,
    scale: Option<Fixed>,
}

impl<'a, S> TransformSink<'a, S> {
    pub(crate) fn new(inner: &'a mut S, transform: Transform) -> Self {
        Self {
            inner,
            matrix: (transform.matrix != Matrix::IDENTITY).then_some(transform.matrix),
            scale: transform.scale,
        }
    }

    fn transform(&self, x: Fixed, y: Fixed) -> (Fixed, Fixed) {
        // FreeType multiplies by 1/64 and drops the low 10 bits, which
        // gives font units, then applies the matrix.
        let x = Fixed::from_bits((x * ONE_OVER_64).to_bits() >> 10);
        let y = Fixed::from_bits((y * ONE_OVER_64).to_bits() >> 10);
        let (x, y) = match &self.matrix {
            Some(matrix) => matrix.transform(x, y),
            None => (x, y),
        };
        match self.scale {
            // Scaled to 26.6, then converted to 16.16.
            Some(scale) => (
                Fixed::from_bits((x * scale).to_bits() << 10),
                Fixed::from_bits((y * scale).to_bits() << 10),
            ),
            // Integer font units to 16.16.
            None => (
                Fixed::from_bits(x.to_bits() << 16),
                Fixed::from_bits(y.to_bits() << 16),
            ),
        }
    }
}

impl<S: CommandSink> CommandSink for TransformSink<'_, S> {
    fn move_to(&mut self, x: Fixed, y: Fixed) {
        let (x, y) = self.transform(x, y);
        self.inner.move_to(x, y);
    }

    fn line_to(&mut self, x: Fixed, y: Fixed) {
        let (x, y) = self.transform(x, y);
        self.inner.line_to(x, y);
    }

    fn curve_to(&mut self, cx0: Fixed, cy0: Fixed, cx1: Fixed, cy1: Fixed, x: Fixed, y: Fixed) {
        let (cx0, cy0) = self.transform(cx0, cy0);
        let (cx1, cy1) = self.transform(cx1, cy1);
        let (x, y) = self.transform(x, y);
        self.inner.curve_to(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.inner.close();
    }

    fn finish(&mut self) {
        self.inner.finish();
    }
}

#[derive(Copy, Clone)]
enum Pending {
    Move([Fixed; 2]),
    Line([Fixed; 2]),
    Curve([Fixed; 6]),
}

impl Pending {
    fn target(&self) -> [Fixed; 2] {
        match *self {
            Self::Move(point) | Self::Line(point) => point,
            Self::Curve([.., x, y]) => [x, y],
        }
    }
}

/// Drops empty contours and zero-length lines, as FreeType does.
pub(crate) struct NopFilterSink<'a, S> {
    pub(super) is_open: bool,
    start: Option<[Fixed; 2]>,
    pending: Option<Pending>,
    inner: &'a mut S,
}

impl<'a, S: CommandSink> NopFilterSink<'a, S> {
    pub(crate) fn new(inner: &'a mut S) -> Self {
        Self {
            is_open: false,
            start: None,
            pending: None,
            inner,
        }
    }

    fn flush_pending(&mut self, for_close: bool) {
        match self.pending.take() {
            Some(Pending::Move([x, y])) => {
                if !for_close {
                    self.is_open = true;
                    self.inner.move_to(x, y);
                    self.start = Some([x, y]);
                }
            }
            Some(Pending::Line([x, y])) => {
                if !for_close || self.start != Some([x, y]) {
                    self.inner.line_to(x, y);
                }
            }
            Some(Pending::Curve([cx0, cy0, cx1, cy1, x, y])) => {
                self.inner.curve_to(cx0, cy0, cx1, cy1, x, y);
            }
            None => {}
        }
    }
}

impl<S: CommandSink> CommandSink for NopFilterSink<'_, S> {
    fn move_to(&mut self, x: Fixed, y: Fixed) {
        self.pending = Some(Pending::Move([x, y]));
    }

    fn line_to(&mut self, x: Fixed, y: Fixed) {
        // A line to the current point is dropped.
        if self
            .pending
            .is_some_and(|pending| pending.target() == [x, y])
        {
            return;
        }
        self.flush_pending(false);
        self.pending = Some(Pending::Line([x, y]));
    }

    fn curve_to(&mut self, cx0: Fixed, cy0: Fixed, cx1: Fixed, cy1: Fixed, x: Fixed, y: Fixed) {
        self.flush_pending(false);
        self.pending = Some(Pending::Curve([cx0, cy0, cx1, cy1, x, y]));
    }

    fn close(&mut self) {
        self.flush_pending(true);
        if self.is_open {
            self.inner.close();
            self.is_open = false;
        }
    }

    fn finish(&mut self) {
        self.close();
        self.inner.finish();
    }
}

/// Sends the path to a pen.
pub(super) struct PenSink<'a, P: ?Sized>(pub(super) &'a mut P);

impl<P: OutlinePen + ?Sized> CommandSink for PenSink<'_, P> {
    fn move_to(&mut self, x: Fixed, y: Fixed) {
        self.0.move_to(x.to_f32(), y.to_f32());
    }

    fn line_to(&mut self, x: Fixed, y: Fixed) {
        self.0.line_to(x.to_f32(), y.to_f32());
    }

    fn curve_to(&mut self, cx0: Fixed, cy0: Fixed, cx1: Fixed, cy1: Fixed, x: Fixed, y: Fixed) {
        self.0.curve_to(
            cx0.to_f32(),
            cy0.to_f32(),
            cx1.to_f32(),
            cy1.to_f32(),
            x.to_f32(),
            y.to_f32(),
        );
    }

    fn close(&mut self) {
        self.0.close();
    }
}
