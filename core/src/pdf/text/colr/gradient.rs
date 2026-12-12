//! Convert COLRv1 gradients to the coordinates and normalized stops used
//! by the PDF writer, following the fontations traversal.

use super::ColrBuilder;
use super::paint::{Brush, ColorStop, Extend, Point};

pub(super) enum Gradient {
    Linear([f32; 6]),
    Radial([f32; 6]),
    Sweep([f32; 4]),
}

pub(super) fn fill(
    gradient: Gradient,
    extend: Extend,
    mut stops: Vec<ColorStop>,
    painter: &mut ColrBuilder<'_>,
) {
    let Some((&first, &last)) = stops.first().zip(stops.last()) else {
        return;
    };
    if let Gradient::Linear([x0, y0, x1, y1, x2, y2]) = gradient {
        let axis = Point::new(x1 - x0, y1 - y0);
        let projection = Point::new(x2 - x0, y2 - y0);
        if axis == Point::default()
            || projection == Point::default()
            || axis.x * projection.y - axis.y * projection.x == 0.0
        {
            painter.fill(Brush::Solid {
                palette_index: first.palette_index,
                alpha: first.alpha,
            });
            return;
        }
    }

    let mut range = last.offset - first.offset;
    if range == 0.0 {
        if extend != Extend::Pad {
            return;
        }
        let mut extra = last;
        extra.offset += 1.0;
        stops.push(extra);
        range = 1.0;
    }
    let normalize = |stops: &mut [ColorStop]| {
        let scale = 1.0 / range;
        for stop in stops {
            stop.offset = (stop.offset - first.offset) * scale;
        }
    };
    let needs_normalization = range != 1.0 || first.offset != 0.0;
    let brush = match gradient {
        Gradient::Linear([x0, y0, x1, y1, x2, y2]) => {
            let perpendicular = Point::new(y2 - y0, -(x2 - x0));
            let length =
                (perpendicular.x * perpendicular.x + perpendicular.y * perpendicular.y).sqrt();
            let mut end = Point::new(x0, y0);
            if length != 0.0 {
                let dot = (x1 - x0) * perpendicular.x + (y1 - y0) * perpendicular.y;
                let scale = dot / length;
                end = Point::new(
                    x0 + (perpendicular.x / length) * scale,
                    y0 + (perpendicular.y / length) * scale,
                );
            }
            let mut start = Point::new(x0, y0);
            if needs_normalization {
                let (dx, dy) = (end.x - start.x, end.y - start.y);
                end = Point::new(start.x + dx * last.offset, start.y + dy * last.offset);
                start = Point::new(start.x + dx * first.offset, start.y + dy * first.offset);
                normalize(&mut stops);
            }
            Brush::LinearGradient {
                p0: start,
                p1: end,
                color_stops: &stops,
                extend,
            }
        }
        Gradient::Radial([x0, y0, mut r0, x1, y1, mut r1]) => {
            let mut start = Point::new(x0, y0);
            let mut end = Point::new(x1, y1);
            if needs_normalization {
                let (dx, dy, dr) = (x1 - x0, y1 - y0, r1 - r0);
                end = Point::new(x0 + dx * last.offset, y0 + dy * last.offset);
                start = Point::new(x0 + dx * first.offset, y0 + dy * first.offset);
                r1 = r0 + dr * last.offset;
                r0 += dr * first.offset;
                normalize(&mut stops);
            }
            Brush::RadialGradient {
                c0: start,
                r0,
                c1: end,
                r1,
                color_stops: &stops,
                extend,
            }
        }
        Gradient::Sweep([cx, cy, start, end]) => {
            let start = start * 180.0 + 180.0;
            let end = end * 180.0 + 180.0;
            let sector = end - start;
            let mut start_angle = 360.0 - (start + sector * first.offset);
            let mut end_angle = 360.0 - (start + sector * last.offset);
            normalize(&mut stops);
            // The writer uses clockwise angles.
            if start_angle >= end_angle {
                std::mem::swap(&mut start_angle, &mut end_angle);
                stops.reverse();
                for stop in &mut stops {
                    stop.offset = 1.0 - stop.offset;
                }
            }
            if start_angle == end_angle && extend != Extend::Pad {
                return;
            }
            Brush::SweepGradient {
                c0: Point::new(cx, cy),
                start_angle,
                end_angle,
                color_stops: &stops,
                extend,
            }
        }
    };
    painter.fill(brush);
}
