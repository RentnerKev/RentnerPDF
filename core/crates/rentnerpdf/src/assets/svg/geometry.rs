//! The curve segments usvg derives from SVG geometry, measured before it
//! converts anything.
//!
//! Path data is read with svgtypes' parser and every arc is split with
//! kurbo, the code usvg runs, so the count is exact: an arc's segment count
//! grows with the sixth root of its radius, and a path such as
//! `M0 0 A1 1 0 1 0 1e300 0` would otherwise make svgtypes produce segments
//! until memory runs out. Commands that produce no segment (`ZZ`, an arc of
//! zero sweep) make svgtypes recurse once each, so long runs of them would
//! overflow the stack. Circles, ellipses and rounded rectangles are split
//! the same way from their radii.

use std::f64::consts::PI;

use kurbo::{Arc, PathEl, Point, SvgArc, Vec2};
use svgtypes::{Length, LengthUnit, PathParser, PathSegment, PointsParser};

/// The most cubic segments one arc may be split into. Legitimate arcs stay
/// far below: a full circle of radius 10^17 user units needs about 1,500.
pub(super) const MAX_ARC_SEGMENTS: u64 = 65_536;

/// [`MAX_ARC_SEGMENTS`] as a float, for kurbo's segment formula.
const MAX_ARC_SEGMENTS_F64: f64 = 65_536.0;

/// The most path commands in a row that add no segment.
pub(super) const MAX_EMPTY_RUN: u32 = 64;

/// The flattening tolerance svgtypes and usvg pass to kurbo.
const TOLERANCE: f64 = 0.1;

/// Why path data is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PathProblem {
    /// An arc would be split into more than [`MAX_ARC_SEGMENTS`] segments.
    HugeArc,
    /// More than [`MAX_EMPTY_RUN`] commands in a row add no segment.
    EmptyRun,
    /// The segments exceed the budget the caller passed.
    TooMany,
}

/// The last segment svgtypes emitted, as far as the next command cares.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Previous {
    None,
    ClosePath,
    Other,
}

/// The segments svgtypes' `SimplifyingPathParser` emits for path data
/// `d`, following its current-point rules; parsing stops at the first
/// error, as usvg's does. Counting stops beyond `budget` segments, before
/// the arcs are split.
pub(super) fn path_segments(d: &str, budget: u64) -> Result<u64, PathProblem> {
    let mut point = Point::ZERO;
    let mut start = Point::ZERO;
    let mut previous = Previous::None;
    let mut segments: u64 = 0;
    let mut empty_run: u32 = 0;
    for segment in PathParser::from(d) {
        let Ok(segment) = segment else {
            break;
        };
        let mut emitted: u64 = 0;
        // A command after `Z` other than `M` or `Z` starts at the subpath
        // start with an implicit move.
        if previous == Previous::ClosePath
            && !matches!(
                segment,
                PathSegment::MoveTo { .. } | PathSegment::ClosePath { .. }
            )
        {
            emitted += 1;
            previous = Previous::Other;
            point = start;
        }
        let relative = |abs: bool, x: f64, y: f64| {
            if abs {
                Point::new(x, y)
            } else {
                Point::new(point.x + x, point.y + y)
            }
        };
        match segment {
            PathSegment::MoveTo { abs, x, y } => {
                point = relative(abs, x, y);
                start = point;
                emitted += 1;
            }
            PathSegment::LineTo { abs, x, y }
            | PathSegment::SmoothQuadratic { abs, x, y }
            | PathSegment::Quadratic { abs, x, y, .. }
            | PathSegment::SmoothCurveTo { abs, x, y, .. }
            | PathSegment::CurveTo { abs, x, y, .. } => {
                point = relative(abs, x, y);
                emitted += 1;
            }
            PathSegment::HorizontalLineTo { abs, x } => {
                point = relative(abs, x, if abs { point.y } else { 0.0 });
                emitted += 1;
            }
            PathSegment::VerticalLineTo { abs, y } => {
                point = relative(abs, if abs { point.x } else { 0.0 }, y);
                emitted += 1;
            }
            PathSegment::EllipticalArc {
                abs,
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                x,
                y,
            } => {
                let to = relative(abs, x, y);
                let arc = SvgArc {
                    from: point,
                    to,
                    radii: Vec2::new(rx, ry),
                    x_rotation: x_axis_rotation.to_radians(),
                    large_arc,
                    sweep,
                };
                match Arc::from_svg_arc(&arc) {
                    Some(arc) => {
                        let (count, end) = split_arc(&arc, budget.saturating_sub(segments))?;
                        emitted += count;
                        if let Some(end) = end {
                            point = end;
                        }
                    }
                    None => {
                        point = to;
                        emitted += 1;
                    }
                }
            }
            PathSegment::ClosePath { .. } => {
                // A `Z` right after a `Z` adds nothing.
                if previous != Previous::ClosePath {
                    emitted += 1;
                    point = start;
                    previous = Previous::ClosePath;
                }
            }
        }
        if emitted > 0 && previous != Previous::ClosePath {
            previous = Previous::Other;
        }
        segments = segments.saturating_add(emitted);
        if segments > budget {
            return Err(PathProblem::TooMany);
        }
        empty_run = if emitted == 0 { empty_run + 1 } else { 0 };
        if empty_run > MAX_EMPTY_RUN {
            return Err(PathProblem::EmptyRun);
        }
    }
    Ok(segments)
}

/// How many cubic segments kurbo splits `arc` into at svgtypes' tolerance,
/// and the end of the last one (svgtypes continues from there); at most
/// `budget`.
fn split_arc(arc: &Arc, budget: u64) -> Result<(u64, Option<Point>), PathProblem> {
    // kurbo's `Arc::append_iter`: segments per full turn from the radius,
    // scaled by the sweep, then truncated to `usize` (NaN becomes 0).
    let scaled_err = arc.radii.x.max(arc.radii.y) / TOLERANCE;
    let n_err = (1.1163 * scaled_err).powf(1.0 / 6.0).max(3.999_999);
    let n = (n_err * arc.sweep_angle.abs() * (1.0 / (2.0 * PI))).ceil();
    if n.is_nan() {
        return Ok((0, None));
    }
    if n > MAX_ARC_SEGMENTS_F64 {
        return Err(PathProblem::HugeArc);
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a non-negative integer of at most 2^16"
    )]
    let n = n as u64;
    if n > budget {
        return Err(PathProblem::TooMany);
    }
    let mut count = 0;
    let mut end = None;
    for element in arc.append_iter(TOLERANCE) {
        if let PathEl::CurveTo(_, _, point) = element {
            count += 1;
            end = Some(point);
        }
    }
    Ok((count, end))
}

/// The segments of a `points` list (polyline, polygon).
pub(super) fn points_segments(points: &str) -> u64 {
    PointsParser::from(points)
        .count()
        .try_into()
        .unwrap_or(u64::MAX)
}

/// The cubic segments of an ellipse (four quarter arcs, as usvg draws
/// circles, ellipses and rounded rectangle corners) with radius `radius`
/// in user units; usvg computes lengths in `f32`, so larger radii are
/// invalid and draw nothing.
pub(super) fn ellipse_segments(radius: f64) -> u64 {
    if radius.is_nan() || radius <= 0.0 {
        return 0;
    }
    let radius = radius.min(f64::from(f32::MAX));
    let n_err = (1.1163 * radius / TOLERANCE).powf(1.0 / 6.0).max(3.999_999);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positive and below 2^22 for any f32 radius"
    )]
    let quarter = (n_err * 0.25).ceil() as u64;
    quarter.saturating_mul(4)
}

/// What relative lengths are resolved against, as upper bounds.
#[derive(Debug, Clone, Copy)]
pub(super) struct LengthBounds {
    /// The largest font size any element can have (`em`, `ex`).
    pub(super) font_size: f64,
    /// The largest viewport side (`%`).
    pub(super) viewport: f64,
}

/// An upper bound of a length attribute in user units; `None` for values
/// that are not lengths (usvg ignores them).
pub(super) fn length_bound(value: &str, bounds: LengthBounds) -> Option<f64> {
    let length: Length = value.trim().parse().ok()?;
    let number = length.number.abs();
    Some(match length.unit {
        LengthUnit::Em => number * bounds.font_size,
        LengthUnit::Ex => number * bounds.font_size / 2.0,
        LengthUnit::Percent => number / 100.0 * bounds.viewport,
        unit => number * absolute_factor(unit),
    })
}

/// User units per unit at usvg's 96 dpi; relative units count as 1.
pub(super) fn absolute_factor(unit: LengthUnit) -> f64 {
    match unit {
        LengthUnit::In => 96.0,
        LengthUnit::Cm => 96.0 / 2.54,
        LengthUnit::Mm => 96.0 / 25.4,
        LengthUnit::Pt => 4.0 / 3.0,
        LengthUnit::Pc => 16.0,
        LengthUnit::None
        | LengthUnit::Px
        | LengthUnit::Em
        | LengthUnit::Ex
        | LengthUnit::Percent => 1.0,
    }
}
