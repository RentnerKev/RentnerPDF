//! Rectangles and paths in the pixels of the page.

use super::pixels::PixelRect;
use crate::geometry::{Affine, BezPath, PathEl, Point, Rect};

pub(super) fn intersect_rects(a: Rect, b: Rect) -> Rect {
    let x0 = a.x0.max(b.x0);
    let y0 = a.y0.max(b.y0);
    let x1 = a.x1.min(b.x1);
    let y1 = a.y1.min(b.y1);
    if x0 >= x1 || y0 >= y1 {
        Rect::ZERO
    } else {
        Rect::new(x0, y0, x1, y1)
    }
}

pub(super) fn transform_axis_aligned_rect(rect: Rect, transform: Affine) -> Option<Rect> {
    let [a, b, c, d, e, f] = transform.as_coeffs();
    if b != 0.0 || c != 0.0 {
        return None;
    }
    let x0 = a * rect.x0 + e;
    let x1 = a * rect.x1 + e;
    let y0 = d * rect.y0 + f;
    let y1 = d * rect.y1 + f;
    Some(Rect::new(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)))
}

pub(super) fn axis_aligned_rect(path: &BezPath) -> Option<Rect> {
    let mut points = [Point::ZERO; 5];
    let mut count = 0usize;
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if count != 0 {
                    return None;
                }
                points[0] = p;
                count = 1;
            }
            PathEl::LineTo(p) => {
                if count == 0 || count >= 5 {
                    return None;
                }
                points[count] = p;
                count += 1;
            }
            PathEl::ClosePath => {
                if count == 5 && points[4] == points[0] {
                    count = 4;
                }
                if count != 4 {
                    return None;
                }
            }
            PathEl::QuadTo(..) | PathEl::CurveTo(..) => return None,
        }
    }
    if count == 5 && points[4] == points[0] {
        count = 4;
    }
    if count != 4 {
        return None;
    }
    let [p0, p1, p2, p3] = [points[0], points[1], points[2], points[3]];
    let horizontal_first = p0.y == p1.y && p1.x == p2.x && p2.y == p3.y && p3.x == p0.x;
    let vertical_first = p0.x == p1.x && p1.y == p2.y && p2.x == p3.x && p3.y == p0.y;
    if !horizontal_first && !vertical_first {
        return None;
    }
    let x0 = p0.x.min(p2.x);
    let x1 = p0.x.max(p2.x);
    let y0 = p0.y.min(p2.y);
    let y1 = p0.y.max(p2.y);
    Some(Rect::new(x0, y0, x1, y1))
}

pub(super) fn path_pixel_bounds(path: &BezPath, size: (usize, usize)) -> PixelRect {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut include = |p: Point| {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    };
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => include(p),
            PathEl::QuadTo(a, p) => {
                include(a);
                include(p);
            }
            PathEl::CurveTo(a, b, p) => {
                include(a);
                include(b);
                include(p);
            }
            PathEl::ClosePath => {}
        }
    }
    if !min_x.is_finite() || !max_x.is_finite() || !min_y.is_finite() || !max_y.is_finite() {
        return PixelRect::full(size);
    }
    PixelRect::from_rect(Rect::new(min_x, min_y, max_x, max_y), size)
}
