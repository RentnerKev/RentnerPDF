//! Single-precision geometry for the PDF writer.
//!
//! The display list and the SVG converter compute in `f32`. These helpers do
//! that arithmetic (and the validation of rectangles, sizes and paths) in
//! `f32` and convert to the output's `f64` geometry only at the boundary, so
//! the numbers written to the file do not depend on the output's precision.

use rentnerpdf_pdf::geometry::{Affine, BezPath, Point, Rect as PdfRect, Size as PdfSize};

/// A rectangle with finite edges, `left <= right` and `top <= bottom`, whose
/// width and height are finite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Rect {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Rect {
    pub(super) fn from_ltrb(left: f32, top: f32, right: f32, bottom: f32) -> Option<Self> {
        let finite = [left, top, right, bottom].iter().all(|v| v.is_finite());
        if finite
            && left <= right
            && top <= bottom
            && (right - left).is_finite()
            && (bottom - top).is_finite()
        {
            Some(Self {
                left,
                top,
                right,
                bottom,
            })
        } else {
            None
        }
    }

    pub(super) fn from_xywh(x: f32, y: f32, width: f32, height: f32) -> Option<Self> {
        Self::from_ltrb(x, y, width + x, height + y)
    }

    pub(super) fn width(self) -> f32 {
        self.right - self.left
    }

    pub(super) fn height(self) -> f32 {
        self.bottom - self.top
    }

    /// The rectangle in the output's geometry.
    pub(super) fn to_pdf(self) -> PdfRect {
        PdfRect::new(
            f64::from(self.left),
            f64::from(self.top),
            f64::from(self.right),
            f64::from(self.bottom),
        )
    }

    /// The closed outline, starting at the top left corner.
    pub(super) fn path(self) -> Option<BezPath> {
        let mut builder = PathBuilder::new();
        builder.move_to(self.left, self.top);
        builder.line_to(self.right, self.top);
        builder.line_to(self.right, self.bottom);
        builder.line_to(self.left, self.bottom);
        builder.close();
        builder.finish()
    }
}

/// A size with a positive, finite width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Size {
    width: f32,
    height: f32,
}

impl Size {
    pub(super) fn from_wh(width: f32, height: f32) -> Option<Self> {
        let valid = |value: f32| value.is_finite() && value > 0.0;
        (valid(width) && valid(height)).then_some(Self { width, height })
    }

    pub(super) fn width(self) -> f32 {
        self.width
    }

    pub(super) fn height(self) -> f32 {
        self.height
    }

    /// The size in the output's geometry.
    pub(super) fn to_pdf(self) -> PdfSize {
        PdfSize::new(f64::from(self.width), f64::from(self.height))
    }
}

/// A point in the output's geometry.
pub(super) fn point(x: f32, y: f32) -> Point {
    Point::new(f64::from(x), f64::from(y))
}

/// The matrix `[a b c d e f]` of a PDF `cm` operator.
pub(super) fn transform(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32) -> Affine {
    Affine::new([a, b, c, d, e, f].map(f64::from))
}

/// A translation.
pub(super) fn translate(x: f32, y: f32) -> Affine {
    transform(1.0, 0.0, 0.0, 1.0, x, y)
}

/// A scale around the origin.
pub(super) fn scale(x: f32, y: f32) -> Affine {
    transform(x, 0.0, 0.0, y, 0.0, 0.0)
}

/// One element of a path under construction.
#[derive(Debug, Clone, Copy)]
enum Element {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

/// Builds a path from single-precision segments.
///
/// A move that follows a move replaces it, a segment after a close or at the
/// start begins a new subpath, and a repeated close is dropped. A path that
/// is empty, only a move, or has a non-finite extent is not built.
#[derive(Debug)]
pub(super) struct PathBuilder {
    elements: Vec<Element>,
    move_required: bool,
    last_move: (f32, f32),
}

impl PathBuilder {
    pub(super) fn new() -> Self {
        Self {
            elements: Vec::new(),
            move_required: true,
            last_move: (0.0, 0.0),
        }
    }

    pub(super) fn move_to(&mut self, x: f32, y: f32) {
        if let Some(Element::Move(..)) = self.elements.last() {
            self.elements.pop();
        }
        self.elements.push(Element::Move(x, y));
        self.last_move = (x, y);
        self.move_required = false;
    }

    fn inject_move(&mut self) {
        if self.move_required {
            let (x, y) = self.last_move;
            self.move_to(x, y);
        }
    }

    pub(super) fn line_to(&mut self, x: f32, y: f32) {
        self.inject_move();
        self.elements.push(Element::Line(x, y));
    }

    pub(super) fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.inject_move();
        self.elements.push(Element::Quad(x1, y1, x, y));
    }

    pub(super) fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.inject_move();
        self.elements.push(Element::Cubic(x1, y1, x2, y2, x, y));
    }

    pub(super) fn close(&mut self) {
        if !self.elements.is_empty() && !matches!(self.elements.last(), Some(Element::Close)) {
            self.elements.push(Element::Close);
        }
        self.move_required = true;
    }

    pub(super) fn finish(self) -> Option<BezPath> {
        if self.elements.len() <= 1 {
            return None;
        }
        let mut min = (f32::INFINITY, f32::INFINITY);
        let mut max = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        let mut finite = true;
        let mut include = |x: f32, y: f32| {
            finite &= x.is_finite() && y.is_finite();
            min = (min.0.min(x), min.1.min(y));
            max = (max.0.max(x), max.1.max(y));
        };
        let mut path = BezPath::new();
        for element in &self.elements {
            match *element {
                Element::Move(x, y) => {
                    include(x, y);
                    path.move_to(point(x, y));
                }
                Element::Line(x, y) => {
                    include(x, y);
                    path.line_to(point(x, y));
                }
                Element::Quad(x1, y1, x, y) => {
                    include(x1, y1);
                    include(x, y);
                    path.quad_to(point(x1, y1), point(x, y));
                }
                Element::Cubic(x1, y1, x2, y2, x, y) => {
                    include(x1, y1);
                    include(x2, y2);
                    include(x, y);
                    path.curve_to(point(x1, y1), point(x2, y2), point(x, y));
                }
                Element::Close => path.close_path(),
            }
        }
        (finite && (max.0 - min.0).is_finite() && (max.1 - min.1).is_finite()).then_some(path)
    }
}
