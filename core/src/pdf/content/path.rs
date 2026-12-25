//! The segments and bounds of paths.

use crate::geometry::matrix::{Bounds, Matrix};
use crate::geometry::{BezPath, Cap, Join, PathEl, Point, Shape, Stroke as PathStroke, stroke};
use crate::pdf::paint::{LineCap, LineJoin, Stroke};

/// A path segment in single precision.
#[derive(Clone, Copy)]
pub(super) enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

/// The path as the drawing code sees it: coordinates in single precision, consecutive moves
/// collapsed, a missing leading move and the move after a close inserted, trailing moves
/// dropped.
pub(super) fn segments(path: &BezPath) -> Vec<Seg> {
    let point = |p: Point| (p.x as f32, p.y as f32);
    let mut out: Vec<Seg> = Vec::new();
    let mut last_move = (0.0, 0.0);
    let mut move_required = true;
    for element in path.iter() {
        match element {
            PathEl::MoveTo(p) => {
                let (x, y) = point(p);
                if matches!(out.last(), Some(Seg::Move(..))) {
                    out.pop();
                }
                out.push(Seg::Move(x, y));
                last_move = (x, y);
                move_required = false;
            }
            PathEl::ClosePath => {
                if !out.is_empty() && !matches!(out.last(), Some(Seg::Close)) {
                    out.push(Seg::Close);
                }
                move_required = true;
            }
            other => {
                if move_required {
                    out.push(Seg::Move(last_move.0, last_move.1));
                    move_required = false;
                }
                match other {
                    PathEl::LineTo(p) => {
                        let (x, y) = point(p);
                        out.push(Seg::Line(x, y));
                    }
                    PathEl::QuadTo(a, b) => {
                        let (ax, ay) = point(a);
                        let (bx, by) = point(b);
                        out.push(Seg::Quad(ax, ay, bx, by));
                    }
                    PathEl::CurveTo(a, b, c) => {
                        let (ax, ay) = point(a);
                        let (bx, by) = point(b);
                        let (cx, cy) = point(c);
                        out.push(Seg::Cubic(ax, ay, bx, by, cx, cy));
                    }
                    PathEl::MoveTo(_) | PathEl::ClosePath => {}
                }
            }
        }
    }
    if matches!(out.last(), Some(Seg::Move(..))) {
        out.pop();
    }
    out
}

/// The box around all points of the path, control points included.
pub(super) fn bounds_of(segs: &[Seg]) -> Option<Bounds> {
    let mut bounds: Option<Bounds> = None;
    let mut add = |x: f32, y: f32| {
        let point = Bounds::from_ltrb(x, y, x, y);
        match &mut bounds {
            Some(bounds) => bounds.expand(&point),
            None => bounds = Some(point),
        }
    };
    for seg in segs {
        match *seg {
            Seg::Move(x, y) | Seg::Line(x, y) => add(x, y),
            Seg::Quad(a, b, c, d) => {
                add(a, b);
                add(c, d);
            }
            Seg::Cubic(a, b, c, d, e, f) => {
                add(a, b);
                add(c, d);
                add(e, f);
            }
            Seg::Close => {}
        }
    }
    bounds.filter(|b| {
        b.left.is_finite() && b.top.is_finite() && b.right.is_finite() && b.bottom.is_finite()
    })
}

/// The box of the outline of the stroked path.
pub(super) fn stroke_bounds(stroke_style: &Stroke, path: &BezPath) -> Option<Bounds> {
    let mut style = PathStroke::new(f64::from(stroke_style.width))
        .with_miter_limit(f64::from(stroke_style.miter_limit))
        .with_cap(match stroke_style.line_cap {
            LineCap::Butt => Cap::Butt,
            LineCap::Round => Cap::Round,
            LineCap::Square => Cap::Square,
        })
        .with_join(match stroke_style.line_join {
            LineJoin::Miter => Join::Miter,
            LineJoin::Round => Join::Round,
            LineJoin::Bevel => Join::Bevel,
        });
    if let Some(dash) = &stroke_style.dash {
        style = style.with_dashes(
            f64::from(dash.offset),
            dash.array.iter().map(|length| f64::from(*length)),
        );
    }
    let outline = stroke(path.iter(), &style, 0.1);
    if outline.is_empty() {
        return None;
    }
    Bounds::from_rect(outline.bounding_box())
}

pub(super) fn map_segment(seg: Seg, transform: Matrix) -> Seg {
    let map = |x, y| transform.map(x, y);
    match seg {
        Seg::Move(x, y) => {
            let (x, y) = map(x, y);
            Seg::Move(x, y)
        }
        Seg::Line(x, y) => {
            let (x, y) = map(x, y);
            Seg::Line(x, y)
        }
        Seg::Quad(a, b, c, d) => {
            let (a, b) = map(a, b);
            let (c, d) = map(c, d);
            Seg::Quad(a, b, c, d)
        }
        Seg::Cubic(a, b, c, d, e, f) => {
            let (a, b) = map(a, b);
            let (c, d) = map(c, d);
            let (e, f) = map(e, f);
            Seg::Cubic(a, b, c, d, e, f)
        }
        Seg::Close => Seg::Close,
    }
}
