//! Vector drawings: the display-list content of an SVG (D-20), built once
//! by the SVG converter (`crate::svg`) and drawn by the PDF writer wherever
//! the SVG's box is.
//!
//! A drawing is a flat list of operations in SVG user units (the natural
//! size of the SVG, origin top left). Groups are bracketed by a push
//! operation and its [`VectorOp::Pop`], so neither the converter nor the
//! writer recurses over the nesting of the markup; only the content of an
//! alpha mask (a clip path that a PDF clip path cannot express) is a
//! drawing of its own, nested at most `svg::MAX_CLIP_DEPTH` levels deep.

use std::sync::Arc;

use crate::assets::RasterImage;
use crate::geometry;
use crate::text::{FontInstance, ShapedGlyph};

/// The content of an SVG at its natural size.
#[derive(Debug, Default)]
pub(crate) struct Drawing {
    pub(crate) ops: Vec<VectorOp>,
}

impl Drawing {
    /// The path of a drawing that is nothing but one filled path.
    pub(crate) fn only_fill(&self) -> Option<(&Arc<VectorPath>, &VectorFill)> {
        match self.ops.as_slice() {
            [
                VectorOp::Path(PathItem {
                    path,
                    fill: Some(fill),
                    stroke: None,
                }),
            ] => Some((path, fill)),
            _ => None,
        }
    }
}

/// One drawing operation; every push is ended by exactly one `Pop`.
#[derive(Debug)]
pub(crate) enum VectorOp {
    /// Content until the matching `Pop` is transformed.
    PushTransform(Affine),
    /// Content until the matching `Pop` is clipped.
    PushClip(Clip),
    /// Content until the matching `Pop` is drawn as one group with this
    /// opacity (`0.0..1.0`).
    PushOpacity(f32),
    Pop,
    Path(PathItem),
    Text(Box<TextItem>),
    Image(ImageItem),
}

/// An affine transform `[a b c d e f]`, as SVG and PDF write them: a point
/// `(x, y)` maps to `(a·x + c·y + e, b·x + d·y + f)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Affine(pub(crate) [f32; 6]);

impl From<Affine> for geometry::Affine {
    fn from(Affine(values): Affine) -> Self {
        Self::new(values.map(f64::from))
    }
}

/// A path: subpaths of lines and Bézier curves in user units.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct VectorPath {
    pub(crate) segments: Vec<Segment>,
}

impl VectorPath {
    /// Whether nothing of the path is outside of `(0, 0, width, height)`,
    /// where its control points count as well.
    pub(crate) fn is_within(&self, width: f32, height: f32) -> bool {
        let inside = |x: f32, y: f32| (0.0..=width).contains(&x) && (0.0..=height).contains(&y);
        self.segments.iter().all(|segment| match *segment {
            Segment::MoveTo(x, y) | Segment::LineTo(x, y) => inside(x, y),
            Segment::QuadTo(ax, ay, x, y) => inside(ax, ay) && inside(x, y),
            Segment::CubicTo(ax, ay, bx, by, x, y) => {
                inside(ax, ay) && inside(bx, by) && inside(x, y)
            }
            Segment::Close => true,
        })
    }

    /// The path scaled by `(sx, sy)` and then moved to `(x, y)`.
    pub(crate) fn placed(&self, (x, y): (f32, f32), (sx, sy): (f32, f32)) -> Self {
        let place = |px: f32, py: f32| (x + px * sx, y + py * sy);
        let segments = self.segments.iter().map(|segment| match *segment {
            Segment::MoveTo(px, py) => {
                let (px, py) = place(px, py);
                Segment::MoveTo(px, py)
            }
            Segment::LineTo(px, py) => {
                let (px, py) = place(px, py);
                Segment::LineTo(px, py)
            }
            Segment::QuadTo(ax, ay, px, py) => {
                let ((ax, ay), (px, py)) = (place(ax, ay), place(px, py));
                Segment::QuadTo(ax, ay, px, py)
            }
            Segment::CubicTo(ax, ay, bx, by, px, py) => {
                let ((ax, ay), (bx, by)) = (place(ax, ay), place(bx, by));
                let (px, py) = place(px, py);
                Segment::CubicTo(ax, ay, bx, by, px, py)
            }
            Segment::Close => Segment::Close,
        });
        Self {
            segments: segments.collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Segment {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FillRule {
    NonZero,
    EvenOdd,
}

/// What a path or text is filled or stroked with.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Paint {
    /// Gamma-encoded sRGB channels, each `0.0..=1.0`.
    Color([f32; 3]),
    Gradient(Arc<Gradient>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Gradient {
    pub(crate) kind: GradientKind,
    /// From the gradient's coordinates to the user space of the painted
    /// element (its bounding box for `objectBoundingBox` units, then the
    /// `gradientTransform`).
    pub(crate) transform: Affine,
    pub(crate) spread: Spread,
    /// At least two stops, offsets ascending in `0.0..=1.0`.
    pub(crate) stops: Arc<[Stop]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum GradientKind {
    Linear {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    /// The focal circle `(fx, fy, fr)` to the end circle `(cx, cy, r)`.
    Radial {
        cx: f32,
        cy: f32,
        r: f32,
        fx: f32,
        fy: f32,
        fr: f32,
    },
    /// Once around the origin, clockwise from the x axis.
    Conic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spread {
    Pad,
    Reflect,
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stop {
    pub(crate) offset: f32,
    pub(crate) color: [f32; 3],
    pub(crate) opacity: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VectorFill {
    pub(crate) paint: Paint,
    pub(crate) opacity: f32,
    pub(crate) rule: FillRule,
}

impl VectorFill {
    pub(crate) fn is_black(&self) -> bool {
        self.paint == Paint::Color([0.0; 3]) && self.opacity >= 1.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VectorStroke {
    pub(crate) paint: Paint,
    pub(crate) opacity: f32,
    pub(crate) width: f32,
    pub(crate) cap: LineCap,
    pub(crate) join: LineJoin,
    pub(crate) miter_limit: f32,
    /// Dash lengths (an even count, not all zero) and the offset.
    pub(crate) dash: Option<(Vec<f32>, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineCap {
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineJoin {
    Miter,
    Round,
    Bevel,
}

/// A filled and/or stroked path; the fill is painted first.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PathItem {
    /// Shared by every `<use>` copy of the element.
    pub(crate) path: Arc<VectorPath>,
    pub(crate) fill: Option<VectorFill>,
    pub(crate) stroke: Option<VectorStroke>,
}

/// Shaped text from `(x, baseline)`, filled and/or stroked; `text` maps
/// the glyphs back to Unicode, as in a display-list glyph run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextItem {
    pub(crate) font: FontInstance,
    pub(crate) size: f32,
    pub(crate) x: f32,
    pub(crate) baseline: f32,
    pub(crate) text: String,
    pub(crate) glyphs: Vec<ShapedGlyph>,
    pub(crate) fill: Option<VectorFill>,
    pub(crate) stroke: Option<VectorStroke>,
}

/// A raster image drawn into the rectangle `(x, y, width, height)`.
#[derive(Clone)]
pub(crate) struct ImageItem {
    pub(crate) image: Arc<RasterImage>,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

impl std::fmt::Debug for ImageItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImageItem")
            .field("pixels", &(self.image.width, self.image.height))
            .field("rect", &(self.x, self.y, self.width, self.height))
            .finish()
    }
}

/// A clip region.
#[derive(Debug)]
pub(crate) enum Clip {
    /// One path, as PDF clips: what the path covers by `rule`.
    Path(VectorPath, FillRule),
    /// What the drawing covers, as an alpha mask: for clip paths of
    /// several shapes with even-odd rules, children with their own clip
    /// paths, or text.
    Mask(Drawing),
}
