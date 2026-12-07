//! Path data and the basic shapes as paths of lines and Bézier curves.
//!
//! - Path data follows the SVG grammar; on an error the path is drawn up to
//!   the last valid command, as SVG requires. The parser is a loop over
//!   commands: no recursion, whatever the input. Runs of `Z` add one close.
//! - Arcs use the endpoint-to-center conversion of SVG 1.1 (F.6.5) and are
//!   split into at most [`MAX_ARC_SEGMENTS`] cubic curves of at most 90°
//!   each, whatever their radii: the split works on unit vectors with
//!   square roots only, so it needs no angles and no trigonometry beyond
//!   the arc's rotation.
//! - Circles, ellipses and rounded corners are four quarter curves.
//! - Every path is bounded by a segment budget, checked while parsing.

use super::Rect;
use super::number::Scanner;
use crate::display::{Segment, VectorPath};
use crate::math::sin_cos_degrees;

/// Cubic curves per arc at most: three quarter turns and the rest.
pub(super) const MAX_ARC_SEGMENTS: usize = 4;

/// The distance of the control points of a quarter circle of radius 1 from
/// its ends: `4/3 · (√2 − 1)`.
const KAPPA: f64 = 0.552_284_749_830_793_4;

/// The path has more segments than the budget allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TooManySegments;

/// Builds a path in `f64`, counting its segments against a budget.
pub(super) struct PathBuilder {
    segments: Vec<PathSegment>,
    budget: usize,
    /// Start of the current subpath, where `Z` returns to.
    start: (f64, f64),
    current: (f64, f64),
}

enum PathSegment {
    MoveTo([f64; 2]),
    LineTo([f64; 2]),
    QuadTo([f64; 4]),
    CubicTo([f64; 6]),
    Close,
}

impl PathSegment {
    fn into_display_segment(self) -> Option<Segment> {
        Some(match self {
            Self::MoveTo(coords) => {
                let [x, y] = display_coords(coords)?;
                Segment::MoveTo(x, y)
            }
            Self::LineTo(coords) => {
                let [x, y] = display_coords(coords)?;
                Segment::LineTo(x, y)
            }
            Self::QuadTo(coords) => {
                let [x1, y1, x, y] = display_coords(coords)?;
                Segment::QuadTo(x1, y1, x, y)
            }
            Self::CubicTo(coords) => {
                let [x1, y1, x2, y2, x, y] = display_coords(coords)?;
                Segment::CubicTo(x1, y1, x2, y2, x, y)
            }
            Self::Close => Segment::Close,
        })
    }
}

fn display_coords<const N: usize>(coords: [f64; N]) -> Option<[f32; N]> {
    let coords = coords.map(|value| value as f32);
    coords
        .iter()
        .all(|value| value.is_finite())
        .then_some(coords)
}

impl PathBuilder {
    pub(super) fn new(budget: usize) -> Self {
        Self {
            segments: Vec::new(),
            budget,
            start: (0.0, 0.0),
            current: (0.0, 0.0),
        }
    }

    pub(super) fn segment_count(&self) -> usize {
        self.segments.len()
    }

    fn push(&mut self, segment: PathSegment) -> Result<(), TooManySegments> {
        if self.segments.len() >= self.budget {
            return Err(TooManySegments);
        }
        self.segments.push(segment);
        Ok(())
    }

    pub(super) fn move_to(&mut self, x: f64, y: f64) -> Result<(), TooManySegments> {
        // Consecutive moves keep the last one.
        if matches!(self.segments.last(), Some(PathSegment::MoveTo(_))) {
            self.segments.pop();
        }
        self.start = (x, y);
        self.current = (x, y);
        self.push(PathSegment::MoveTo([x, y]))
    }

    pub(super) fn line_to(&mut self, x: f64, y: f64) -> Result<(), TooManySegments> {
        self.current = (x, y);
        self.push(PathSegment::LineTo([x, y]))
    }

    pub(super) fn quad_to(
        &mut self,
        x1: f64,
        y1: f64,
        x: f64,
        y: f64,
    ) -> Result<(), TooManySegments> {
        self.current = (x, y);
        self.push(PathSegment::QuadTo([x1, y1, x, y]))
    }

    pub(super) fn cubic_to(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        x: f64,
        y: f64,
    ) -> Result<(), TooManySegments> {
        self.current = (x, y);
        self.push(PathSegment::CubicTo([x1, y1, x2, y2, x, y]))
    }

    pub(super) fn close(&mut self) -> Result<(), TooManySegments> {
        // A close right after a close or a move adds nothing.
        if matches!(
            self.segments.last(),
            None | Some(PathSegment::Close | PathSegment::MoveTo(_))
        ) {
            return Ok(());
        }
        self.current = self.start;
        self.push(PathSegment::Close)
    }

    /// An elliptical arc from the current point (SVG 1.1, F.6.5).
    pub(super) fn arc_to(&mut self, arc: Arc) -> Result<(), TooManySegments> {
        let (x1, y1) = self.current;
        let Arc {
            rx,
            ry,
            rotation,
            large,
            sweep,
            x: x2,
            y: y2,
        } = arc;
        if x1 == x2 && y1 == y2 {
            return Ok(());
        }
        let (mut rx, mut ry) = (rx.abs(), ry.abs());
        if rx == 0.0 || ry == 0.0 {
            return self.line_to(x2, y2);
        }
        let (sin, cos) = sin_cos_degrees(rotation);
        let dx = (x1 - x2) / 2.0;
        let dy = (y1 - y2) / 2.0;
        let x1p = cos * dx + sin * dy;
        let y1p = -sin * dx + cos * dy;
        // Radii too small for the endpoints grow uniformly.
        let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
        if lambda > 1.0 {
            let factor = lambda.sqrt();
            rx *= factor;
            ry *= factor;
        }
        let (rx2, ry2) = (rx * rx, ry * ry);
        let numerator = rx2 * ry2 - rx2 * y1p * y1p - ry2 * x1p * x1p;
        let denominator = rx2 * y1p * y1p + ry2 * x1p * x1p;
        let mut coefficient = (numerator / denominator).max(0.0).sqrt();
        if large == sweep {
            coefficient = -coefficient;
        }
        let cxp = coefficient * rx * y1p / ry;
        let cyp = -coefficient * ry * x1p / rx;
        let cx = cos * cxp - sin * cyp + (x1 + x2) / 2.0;
        let cy = sin * cxp + cos * cyp + (y1 + y2) / 2.0;
        // The ends on the unit circle.
        let u = ((x1p - cxp) / rx, (y1p - cyp) / ry);
        let v = ((-x1p - cxp) / rx, (-y1p - cyp) / ry);
        let finite = [cx, cy, rx, ry, u.0, u.1, v.0, v.1]
            .iter()
            .all(|value| value.is_finite());
        if !finite {
            return self.line_to(x2, y2);
        }
        let u = normalize(u);
        let v = normalize(v);
        // A positive sweep turns from the x axis towards the y axis.
        let direction = if sweep { 1.0 } else { -1.0 };
        let turn = |p: (f64, f64)| (-direction * p.1, direction * p.0);
        let cross = direction * (u.0 * v.1 - u.1 * v.0);
        let dot = u.0 * v.0 + u.1 * v.1;
        // Full quarter turns before the end's quarter.
        let mut quarters = match (cross >= 0.0, dot >= 0.0) {
            (true, true) => 0,
            (true, false) => 1,
            (false, false) => 2,
            (false, true) => 3,
        };
        // Rounding near 0°, 180° and 360° must not flip the arc's size.
        if large && quarters < 2 {
            quarters = if dot >= 0.0 { 3 } else { 2 };
        } else if !large && quarters > 1 {
            quarters = if dot >= 0.0 { 0 } else { 1 };
        }
        let map = |p: (f64, f64)| {
            let (px, py) = (rx * p.0, ry * p.1);
            (cos * px - sin * py + cx, sin * px + cos * py + cy)
        };
        let mut from = u;
        for _ in 0..quarters.min(MAX_ARC_SEGMENTS - 1) {
            let to = turn(from);
            self.unit_arc(from, to, KAPPA, turn, map, None)?;
            from = to;
        }
        let cos_rest = (from.0 * v.0 + from.1 * v.1).clamp(-1.0, 1.0);
        let sin_rest = (direction * (from.0 * v.1 - from.1 * v.0)).max(0.0);
        // tan(θ/4) from cos θ and sin θ, θ ≤ 90°.
        let half = sin_rest / (1.0 + cos_rest);
        let quarter = half / (1.0 + (1.0 + half * half).sqrt());
        if quarter > 1e-9 || quarters == 0 {
            self.unit_arc(from, v, 4.0 / 3.0 * quarter, turn, map, Some((x2, y2)))?;
        } else if let Some(PathSegment::CubicTo([_, _, _, _, x, y])) = self.segments.last_mut() {
            // Snap the last quarter's end onto the exact end point.
            *x = x2;
            *y = y2;
            self.current = (x2, y2);
        }
        Ok(())
    }

    /// One cubic for the unit-circle arc `from` → `to` (at most 90°) with
    /// control distance `h`, mapped onto the ellipse.
    fn unit_arc(
        &mut self,
        from: (f64, f64),
        to: (f64, f64),
        h: f64,
        turn: impl Fn((f64, f64)) -> (f64, f64),
        map: impl Fn((f64, f64)) -> (f64, f64),
        end: Option<(f64, f64)>,
    ) -> Result<(), TooManySegments> {
        let (ta, tb) = (turn(from), turn(to));
        let c1 = map((from.0 + h * ta.0, from.1 + h * ta.1));
        let c2 = map((to.0 - h * tb.0, to.1 - h * tb.1));
        let (x, y) = end.unwrap_or_else(|| map(to));
        self.cubic_to(c1.0, c1.1, c2.0, c2.1, x, y)
    }

    /// The path in `f32`; `None` if it draws nothing or a coordinate does
    /// not fit `f32`.
    pub(super) fn finish(self) -> Option<VectorPath> {
        let mut segments = Vec::with_capacity(self.segments.len());
        for segment in self.segments {
            segments.push(segment.into_display_segment()?);
        }
        // A trailing move draws nothing.
        while matches!(segments.last(), Some(Segment::MoveTo(..))) {
            segments.pop();
        }
        (!segments.is_empty()).then_some(VectorPath { segments })
    }
}

fn normalize(p: (f64, f64)) -> (f64, f64) {
    let length = (p.0 * p.0 + p.1 * p.1).sqrt();
    if length > 0.0 && length.is_finite() {
        (p.0 / length, p.1 / length)
    } else {
        (1.0, 0.0)
    }
}

/// An `A` command's parameters with an absolute end point.
#[derive(Debug, Clone, Copy)]
pub(super) struct Arc {
    pub(super) rx: f64,
    pub(super) ry: f64,
    pub(super) rotation: f64,
    pub(super) large: bool,
    pub(super) sweep: bool,
    pub(super) x: f64,
    pub(super) y: f64,
}

/// Path data (the `d` attribute) into `builder`.
///
/// # Errors
///
/// [`TooManySegments`] beyond the builder's budget.
pub(super) fn parse_path_data(
    data: &str,
    builder: &mut PathBuilder,
) -> Result<(), TooManySegments> {
    let mut scanner = Scanner::new(data);
    let mut command: Option<u8> = None;
    // The control point a smooth curve reflects: of the last `C`/`S` for
    // `S`, of the last `Q`/`T` for `T`.
    let mut last_cubic: Option<(f64, f64)> = None;
    let mut last_quad: Option<(f64, f64)> = None;
    scanner.skip_spaces();
    loop {
        scanner.skip_spaces();
        let Some(next) = scanner.peek() else {
            break;
        };
        let letter = if next.is_ascii_alphabetic() {
            scanner.advance();
            next
        } else {
            // Repeated parameters repeat the command; after a move they
            // are lines.
            match command {
                Some(b'M') => b'L',
                Some(b'm') => b'l',
                Some(b'Z' | b'z') | None => break,
                Some(previous) => previous,
            }
        };
        // Path data must start with a move.
        if command.is_none() && !matches!(letter, b'M' | b'm') {
            break;
        }
        let relative = letter.is_ascii_lowercase();
        let (ox, oy) = if relative {
            builder.current
        } else {
            (0.0, 0.0)
        };
        let (cx, cy) = builder.current;
        let mut smooth_cubic = None;
        let mut smooth_quad = None;
        let ok = match letter.to_ascii_uppercase() {
            b'M' => match point(&mut scanner) {
                Some((x, y)) => {
                    builder.move_to(ox + x, oy + y)?;
                    true
                }
                None => false,
            },
            b'L' => match point(&mut scanner) {
                Some((x, y)) => {
                    builder.line_to(ox + x, oy + y)?;
                    true
                }
                None => false,
            },
            b'H' => match number(&mut scanner) {
                Some(x) => {
                    builder.line_to(ox + x, cy)?;
                    true
                }
                None => false,
            },
            b'V' => match number(&mut scanner) {
                Some(y) => {
                    builder.line_to(cx, oy + y)?;
                    true
                }
                None => false,
            },
            b'C' => match (
                point(&mut scanner),
                point(&mut scanner),
                point(&mut scanner),
            ) {
                (Some(c1), Some(c2), Some(end)) => {
                    let c2 = (ox + c2.0, oy + c2.1);
                    builder.cubic_to(ox + c1.0, oy + c1.1, c2.0, c2.1, ox + end.0, oy + end.1)?;
                    smooth_cubic = Some(c2);
                    true
                }
                _ => false,
            },
            b'S' => match (point(&mut scanner), point(&mut scanner)) {
                (Some(c2), Some(end)) => {
                    let c1 = last_cubic.map_or((cx, cy), |(px, py)| (2.0 * cx - px, 2.0 * cy - py));
                    let c2 = (ox + c2.0, oy + c2.1);
                    builder.cubic_to(c1.0, c1.1, c2.0, c2.1, ox + end.0, oy + end.1)?;
                    smooth_cubic = Some(c2);
                    true
                }
                _ => false,
            },
            b'Q' => match (point(&mut scanner), point(&mut scanner)) {
                (Some(c), Some(end)) => {
                    let c = (ox + c.0, oy + c.1);
                    builder.quad_to(c.0, c.1, ox + end.0, oy + end.1)?;
                    smooth_quad = Some(c);
                    true
                }
                _ => false,
            },
            b'T' => match point(&mut scanner) {
                Some(end) => {
                    let c = last_quad.map_or((cx, cy), |(px, py)| (2.0 * cx - px, 2.0 * cy - py));
                    builder.quad_to(c.0, c.1, ox + end.0, oy + end.1)?;
                    smooth_quad = Some(c);
                    true
                }
                None => false,
            },
            b'A' => match arc(&mut scanner) {
                Some(mut arc) => {
                    arc.x += ox;
                    arc.y += oy;
                    builder.arc_to(arc)?;
                    true
                }
                None => false,
            },
            b'Z' => {
                builder.close()?;
                true
            }
            _ => false,
        };
        if !ok {
            break;
        }
        last_cubic = smooth_cubic;
        last_quad = smooth_quad;
        command = Some(letter);
        scanner.skip_separator();
    }
    Ok(())
}

fn number(scanner: &mut Scanner<'_>) -> Option<f64> {
    scanner.skip_separator();
    scanner.number()
}

fn point(scanner: &mut Scanner<'_>) -> Option<(f64, f64)> {
    let x = number(scanner)?;
    let y = number(scanner)?;
    Some((x, y))
}

fn arc(scanner: &mut Scanner<'_>) -> Option<Arc> {
    let rx = number(scanner)?;
    let ry = number(scanner)?;
    let rotation = number(scanner)?;
    scanner.skip_separator();
    let large = scanner.flag()?;
    scanner.skip_separator();
    let sweep = scanner.flag()?;
    let (x, y) = point(scanner)?;
    Some(Arc {
        rx,
        ry,
        rotation,
        large,
        sweep,
        x,
        y,
    })
}

/// `points` of `<polyline>` and `<polygon>`: pairs of numbers; an odd last
/// number is ignored.
pub(super) fn parse_points(
    text: &str,
    close: bool,
    builder: &mut PathBuilder,
) -> Result<(), TooManySegments> {
    let mut scanner = Scanner::new(text);
    scanner.skip_spaces();
    let mut first = true;
    while let Some((x, y)) = point(&mut scanner) {
        if first {
            builder.move_to(x, y)?;
            first = false;
        } else {
            builder.line_to(x, y)?;
        }
    }
    if close {
        builder.close()?;
    }
    Ok(())
}

/// A rectangle with corner radii already clamped to half its size.
pub(super) fn rect(
    builder: &mut PathBuilder,
    (x, y, width, height): (f64, f64, f64, f64),
    (rx, ry): (f64, f64),
) -> Result<(), TooManySegments> {
    if rx <= 0.0 || ry <= 0.0 {
        builder.move_to(x, y)?;
        builder.line_to(x + width, y)?;
        builder.line_to(x + width, y + height)?;
        builder.line_to(x, y + height)?;
        return builder.close();
    }
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let (right, bottom) = (x + width, y + height);
    builder.move_to(x + rx, y)?;
    builder.line_to(right - rx, y)?;
    builder.cubic_to(right - rx + kx, y, right, y + ry - ky, right, y + ry)?;
    builder.line_to(right, bottom - ry)?;
    builder.cubic_to(
        right,
        bottom - ry + ky,
        right - rx + kx,
        bottom,
        right - rx,
        bottom,
    )?;
    builder.line_to(x + rx, bottom)?;
    builder.cubic_to(x + rx - kx, bottom, x, bottom - ry + ky, x, bottom - ry)?;
    builder.line_to(x, y + ry)?;
    builder.cubic_to(x, y + ry - ky, x + rx - kx, y, x + rx, y)?;
    builder.close()
}

/// An ellipse from `(cx + rx, cy)` in the positive direction, as SVG
/// defines the path of `<circle>` and `<ellipse>`.
pub(super) fn ellipse(
    builder: &mut PathBuilder,
    (cx, cy): (f64, f64),
    (rx, ry): (f64, f64),
) -> Result<(), TooManySegments> {
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    builder.move_to(cx + rx, cy)?;
    builder.cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry)?;
    builder.cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy)?;
    builder.cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry)?;
    builder.cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy)?;
    builder.close()
}

/// The tight bounding box of a path: curve extrema included, control
/// points that stick out excluded.
pub(super) fn bounds(path: &VectorPath) -> Option<Rect> {
    let mut bounds = Bounds::default();
    let mut current = (0.0_f64, 0.0_f64);
    let mut start = current;
    for segment in &path.segments {
        match *segment {
            Segment::MoveTo(x, y) => {
                current = (f64::from(x), f64::from(y));
                start = current;
                bounds.add(current);
            }
            Segment::LineTo(x, y) => {
                current = (f64::from(x), f64::from(y));
                bounds.add(current);
            }
            Segment::QuadTo(x1, y1, x, y) => {
                let c = (f64::from(x1), f64::from(y1));
                let end = (f64::from(x), f64::from(y));
                // As a cubic with the same shape.
                let c1 = (
                    current.0 + 2.0 / 3.0 * (c.0 - current.0),
                    current.1 + 2.0 / 3.0 * (c.1 - current.1),
                );
                let c2 = (
                    end.0 + 2.0 / 3.0 * (c.0 - end.0),
                    end.1 + 2.0 / 3.0 * (c.1 - end.1),
                );
                bounds.cubic(current, c1, c2, end);
                current = end;
            }
            Segment::CubicTo(x1, y1, x2, y2, x, y) => {
                let end = (f64::from(x), f64::from(y));
                bounds.cubic(
                    current,
                    (f64::from(x1), f64::from(y1)),
                    (f64::from(x2), f64::from(y2)),
                    end,
                );
                current = end;
            }
            Segment::Close => current = start,
        }
    }
    bounds.rect()
}

#[derive(Default)]
struct Bounds {
    min: Option<(f64, f64)>,
    max: (f64, f64),
}

impl Bounds {
    fn add(&mut self, (x, y): (f64, f64)) {
        match &mut self.min {
            None => {
                self.min = Some((x, y));
                self.max = (x, y);
            }
            Some(min) => {
                min.0 = min.0.min(x);
                min.1 = min.1.min(y);
                self.max.0 = self.max.0.max(x);
                self.max.1 = self.max.1.max(y);
            }
        }
    }

    /// The end point and the extrema of a cubic curve: where the derivative
    /// of each coordinate is zero, from its quadratic formula.
    fn cubic(&mut self, p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64)) {
        self.add(p3);
        let axis = |a: f64, b: f64, c: f64, d: f64| {
            // B'(t)/3 = (b−a)(1−t)² + 2(c−b)t(1−t) + (d−c)t²
            let qa = (b - a) - 2.0 * (c - b) + (d - c);
            let qb = 2.0 * ((c - b) - (b - a));
            let qc = b - a;
            let mut roots = [None, None];
            if qa.abs() < 1e-12 {
                if qb.abs() > 1e-12 {
                    roots[0] = Some(-qc / qb);
                }
            } else {
                let discriminant = qb * qb - 4.0 * qa * qc;
                if discriminant >= 0.0 {
                    let root = discriminant.sqrt();
                    roots = [
                        Some((-qb + root) / (2.0 * qa)),
                        Some((-qb - root) / (2.0 * qa)),
                    ];
                }
            }
            roots
        };
        let point = |t: f64| {
            let mt = 1.0 - t;
            let at = |a: f64, b: f64, c: f64, d: f64| {
                mt * mt * mt * a + 3.0 * mt * mt * t * b + 3.0 * mt * t * t * c + t * t * t * d
            };
            (at(p0.0, p1.0, p2.0, p3.0), at(p0.1, p1.1, p2.1, p3.1))
        };
        for root in axis(p0.0, p1.0, p2.0, p3.0)
            .into_iter()
            .chain(axis(p0.1, p1.1, p2.1, p3.1))
            .flatten()
        {
            if root > 0.0 && root < 1.0 {
                self.add(point(root));
            }
        }
    }

    fn rect(&self) -> Option<Rect> {
        let (x, y) = self.min?;
        Some(Rect {
            x,
            y,
            width: self.max.0 - x,
            height: self.max.1 - y,
        })
    }
}
