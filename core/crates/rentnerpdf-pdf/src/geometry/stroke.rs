//! Stroke outlines with PDF line caps, line joins and dash patterns.
//!
//! Curves are flattened within the requested tolerance, so the outline of the flattened
//! centre line stays within that tolerance of the exact one. The outline is meant to be filled
//! with the nonzero winding rule: inner joins pass through the centre line, so overlapping
//! parts add up instead of cancelling.

use std::f64::consts::{FRAC_PI_2, PI};

use super::{BezPath, PathEl, Point, Vec2};

#[cfg(test)]
mod tests;

/// The most segments one curve is flattened into.
const MAX_CURVE_SEGMENTS: f64 = 4096.0;
/// The most dashes and gaps a stroke splits into before it is drawn without its pattern.
const MAX_DASHES: usize = 100_000;
/// Directions closer than this are treated as parallel.
const PARALLEL: f64 = 1.0e-9;

/// The shape at the open ends of a stroke.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cap {
    /// The stroke ends exactly at the end point.
    Butt,
    /// A half circle around the end point.
    Round,
    /// Half a line width beyond the end point.
    Square,
}

/// The shape where two segments of a stroke meet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Join {
    /// The outer corners are connected by a straight line.
    Bevel,
    /// The outer edges are extended until they meet, up to the miter limit.
    Miter,
    /// A circular arc around the corner.
    Round,
}

/// A stroke style in the units of the path it strokes.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    width: f64,
    join: Join,
    miter_limit: f64,
    cap: Cap,
    dash_pattern: Vec<f64>,
    dash_offset: f64,
}

impl Stroke {
    /// A stroke of the given width with round joins and caps and no dashes.
    pub const fn new(width: f64) -> Self {
        Self {
            width,
            join: Join::Round,
            miter_limit: 4.0,
            cap: Cap::Round,
            dash_pattern: Vec::new(),
            dash_offset: 0.0,
        }
    }

    /// Sets the line join.
    pub const fn with_join(mut self, join: Join) -> Self {
        self.join = join;
        self
    }

    /// Sets the miter limit: the longest miter, as a multiple of the line width.
    pub const fn with_miter_limit(mut self, limit: f64) -> Self {
        self.miter_limit = limit;
        self
    }

    /// Sets the line cap of both ends.
    pub const fn with_cap(mut self, cap: Cap) -> Self {
        self.cap = cap;
        self
    }

    /// Sets the dash pattern and its phase. An odd pattern is repeated once, as in PDF.
    pub fn with_dashes(mut self, offset: f64, pattern: impl IntoIterator<Item = f64>) -> Self {
        self.dash_pattern = pattern.into_iter().collect();
        self.dash_offset = offset;
        self
    }

    /// The dash pattern with an even length and the phase within one cycle, or `None` for a
    /// solid stroke. Patterns PDF does not allow (negative or non-finite lengths, a cycle
    /// without length) stroke solid lines.
    fn dashes(&self) -> Option<(Vec<f64>, f64)> {
        if self.dash_pattern.is_empty()
            || self
                .dash_pattern
                .iter()
                .any(|length| !length.is_finite() || *length < 0.0)
            || !self.dash_offset.is_finite()
        {
            return None;
        }
        let mut pattern = self.dash_pattern.clone();
        if pattern.len() % 2 == 1 {
            pattern.extend_from_within(..);
        }
        let cycle: f64 = pattern.iter().sum();
        if !(cycle > 0.0 && cycle.is_finite()) {
            return None;
        }
        let phase = self.dash_offset.rem_euclid(cycle);
        Some((pattern, phase))
    }
}

/// The outline of `path` stroked with `style`, to be filled with the nonzero winding rule.
///
/// `tolerance` is the largest distance between the outline and the exact stroke outline.
/// A path that does not start with a move, a stroke without width and a width or
/// tolerance that is not finite produce an empty outline.
pub fn stroke(path: impl IntoIterator<Item = PathEl>, style: &Stroke, tolerance: f64) -> BezPath {
    let half = style.width / 2.0;
    if !(half > 0.0 && half.is_finite()) || tolerance.is_nan() {
        return BezPath::new();
    }
    let tolerance = tolerance.clamp(2.5e-4, 25.0);
    let mut elements = path.into_iter().peekable();
    if !matches!(elements.peek(), Some(PathEl::MoveTo(_))) {
        return BezPath::new();
    }
    let subpaths = flatten(elements, tolerance, half);
    let pieces = match style.dashes() {
        Some((pattern, phase)) => dash(&subpaths, &pattern, phase).unwrap_or(subpaths),
        None => subpaths,
    };
    let stroker = Stroker {
        half,
        join: style.join,
        cap: style.cap,
        miter_limit: style.miter_limit,
    };
    let mut outline = BezPath::new();
    for piece in &pieces {
        stroker.piece(&mut outline, piece);
    }
    outline
}

/// A flattened subpath or dash.
#[derive(Clone, Debug)]
struct Polyline {
    /// The vertices, without repeated points. A closed polyline does not repeat its start.
    points: Vec<Point>,
    closed: bool,
    /// Whether the subpath drew anything. A lone move draws nothing; a zero-length segment
    /// draws a dot with round caps.
    drawn: bool,
    /// The direction of a polyline with a single point, for square caps of zero-length dashes.
    direction: Option<Vec2>,
}

impl Polyline {
    fn start(point: Point) -> Self {
        Self {
            points: vec![point],
            closed: false,
            drawn: false,
            direction: None,
        }
    }

    fn push(&mut self, point: Point) {
        self.drawn = true;
        if !point.is_finite() {
            return;
        }
        if self.points.last().is_none_or(|last| *last != point) {
            self.points.push(point);
        }
    }

    fn close(&mut self) {
        self.drawn = true;
        if self.points.len() > 1 && self.points.first() == self.points.last() {
            self.points.pop();
        }
        self.closed = self.points.len() > 1;
    }

    /// The segments in order, including the closing segment of a closed polyline.
    fn segments(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        let closing = self
            .closed
            .then(|| (self.points[self.points.len() - 1], self.points[0]));
        self.points
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .chain(closing)
    }
}

/// Flattens curves so the chords and the turn between them stay within `tolerance`, also on
/// the offset edges `half` away from the centre line.
fn flatten(elements: impl Iterator<Item = PathEl>, tolerance: f64, half: f64) -> Vec<Polyline> {
    // The turn per chord that keeps a miter or bevel within the tolerance of the arc.
    let max_turn = (8.0 * tolerance / half).sqrt().min(FRAC_PI_2);
    let mut subpaths = Vec::new();
    let mut current: Option<Polyline> = None;
    let mut last = Point::ZERO;
    for element in elements {
        match element {
            PathEl::MoveTo(point) => {
                subpaths.extend(current.take());
                current = Some(Polyline::start(point));
                last = point;
            }
            PathEl::LineTo(point) => {
                current
                    .get_or_insert_with(|| Polyline::start(last))
                    .push(point);
                last = point;
            }
            PathEl::QuadTo(control, end) => {
                let polyline = current.get_or_insert_with(|| Polyline::start(last));
                let deviation = (last.to_vec2() - 2.0 * control.to_vec2() + end.to_vec2()).hypot();
                let turn = turn(&[last, control, end]);
                let count = segments(0.25 * deviation, turn, tolerance, max_turn);
                for step in 1..=count {
                    let t = step as f64 / count as f64;
                    let mt = 1.0 - t;
                    let point = (last.to_vec2() * (mt * mt)
                        + control.to_vec2() * (2.0 * mt * t)
                        + end.to_vec2() * (t * t))
                        .to_point();
                    polyline.push(if step == count { end } else { point });
                }
                last = end;
            }
            PathEl::CurveTo(first, second, end) => {
                let polyline = current.get_or_insert_with(|| Polyline::start(last));
                let deviation = (last.to_vec2() - 2.0 * first.to_vec2() + second.to_vec2())
                    .hypot()
                    .max((first.to_vec2() - 2.0 * second.to_vec2() + end.to_vec2()).hypot());
                let turn = turn(&[last, first, second, end]);
                let count = segments(0.75 * deviation, turn, tolerance, max_turn);
                for step in 1..=count {
                    let t = step as f64 / count as f64;
                    let mt = 1.0 - t;
                    let point = (last.to_vec2() * (mt * mt * mt)
                        + first.to_vec2() * (3.0 * mt * mt * t)
                        + second.to_vec2() * (3.0 * mt * t * t)
                        + end.to_vec2() * (t * t * t))
                        .to_point();
                    polyline.push(if step == count { end } else { point });
                }
                last = end;
            }
            PathEl::ClosePath => {
                if let Some(mut polyline) = current.take() {
                    polyline.close();
                    last = polyline.points[0];
                    subpaths.push(polyline);
                }
            }
        }
    }
    subpaths.extend(current);
    subpaths
}

/// The number of chords for a curve whose scaled second difference is `deviation` (Wang's
/// bound) and whose control polygon turns by `turn` radians.
fn segments(deviation: f64, turn: f64, tolerance: f64, max_turn: f64) -> usize {
    let by_distance = (deviation / tolerance).sqrt().ceil();
    let by_turn = (turn / max_turn).ceil();
    let count = by_distance.max(by_turn);
    if count.is_finite() {
        count.clamp(1.0, MAX_CURVE_SEGMENTS) as usize
    } else {
        1
    }
}

/// The total turn of a control polygon, which bounds the turn of the curve it controls.
fn turn(points: &[Point]) -> f64 {
    let edges: Vec<Vec2> = points
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .filter(|edge| edge.hypot2() > 0.0)
        .collect();
    edges
        .windows(2)
        .map(|pair| pair[0].cross(pair[1]).atan2(pair[0].dot(pair[1])).abs())
        .sum()
}

/// Splits polylines into dashes. Each subpath restarts the pattern at the phase. Returns
/// `None` when the pattern needs more than [`MAX_DASHES`] dashes or gaps.
fn dash(subpaths: &[Polyline], pattern: &[f64], phase: f64) -> Option<Vec<Polyline>> {
    let mut dashes = Vec::new();
    let mut steps = 0;
    for subpath in subpaths {
        if !subpath.drawn {
            continue;
        }
        // The dash and the length left of it at the phase.
        let mut index = 0;
        let mut left = pattern[0];
        let mut skip = phase;
        while skip > 0.0 {
            if skip >= left {
                skip -= left;
                index = (index + 1) % pattern.len();
                left = pattern[index];
            } else {
                left -= skip;
                skip = 0.0;
            }
        }
        let starts_on = index % 2 == 0;
        let first = dashes.len();
        let mut current: Option<Polyline> = None;
        let mut direction = None;
        for (from, to) in subpath.segments() {
            let along = to - from;
            let length = along.hypot();
            if length <= 0.0 {
                continue;
            }
            let unit = along / length;
            direction = Some(unit);
            let mut travelled = 0.0;
            while travelled < length {
                steps += 1;
                if steps > MAX_DASHES * 2 {
                    return None;
                }
                let on = index % 2 == 0;
                // Zero-length dashes are dots: a round or square cap at a single point.
                if left <= 0.0 {
                    if on {
                        dashes.push(dot(from + unit * travelled, unit));
                    }
                    index = (index + 1) % pattern.len();
                    left = pattern[index];
                    continue;
                }
                let remaining = length - travelled;
                let (step, reached) = if left >= remaining {
                    (remaining, true)
                } else {
                    (left, false)
                };
                travelled = if reached { length } else { travelled + step };
                if on {
                    let piece = current
                        .get_or_insert_with(|| Polyline::start(from + unit * (travelled - step)));
                    piece.push(if reached { to } else { from + unit * travelled });
                }
                left -= step;
                if left <= 0.0 {
                    if on {
                        dashes.extend(current.take());
                    }
                    index = (index + 1) % pattern.len();
                    left = pattern[index];
                }
            }
        }
        if let Some(mut last) = current.take() {
            if subpath.closed && starts_on && dashes.len() > first {
                // The dash across the start of a closed subpath continues its first dash.
                let next = dashes.remove(first);
                for point in next.points {
                    last.push(point);
                }
                dashes.push(last);
            } else if subpath.closed && starts_on {
                // The whole subpath lies within one dash.
                let mut whole = subpath.clone();
                whole.direction = None;
                dashes.push(whole);
            } else {
                dashes.push(last);
            }
        }
        if subpath.points.len() == 1 && starts_on {
            // A degenerate subpath keeps its dot when the pattern starts with a dash.
            let mut point = subpath.clone();
            point.direction = direction;
            dashes.push(point);
        }
    }
    Some(dashes)
}

fn dot(point: Point, direction: Vec2) -> Polyline {
    Polyline {
        points: vec![point],
        closed: false,
        drawn: true,
        direction: Some(direction),
    }
}

struct Stroker {
    half: f64,
    join: Join,
    cap: Cap,
    miter_limit: f64,
}

impl Stroker {
    fn piece(&self, out: &mut BezPath, piece: &Polyline) {
        match piece.points.len() {
            0 => {}
            1 if piece.drawn => self.degenerate(out, piece.points[0], piece.direction),
            1 => {}
            _ if piece.closed => self.closed(out, &piece.points),
            _ => self.open(out, &piece.points),
        }
    }

    /// A subpath or dash of length zero: a dot with round caps and a square with square caps
    /// of a dash, which knows its direction. PDF paints nothing for butt caps.
    fn degenerate(&self, out: &mut BezPath, point: Point, direction: Option<Vec2>) {
        match (self.cap, direction) {
            (Cap::Round, _) => {
                let start = Vec2::new(1.0, 0.0);
                out.move_to(point + start * self.half);
                arc(
                    out,
                    point,
                    self.half,
                    start,
                    -2.0 * PI,
                    point + start * self.half,
                );
                out.close_path();
            }
            (Cap::Square, Some(direction)) => {
                let along = direction * self.half;
                let across = direction.turn_90() * self.half;
                out.move_to(point - along + across);
                out.line_to(point + along + across);
                out.line_to(point + along - across);
                out.line_to(point - along - across);
                out.close_path();
            }
            _ => {}
        }
    }

    fn open(&self, out: &mut BezPath, points: &[Point]) {
        let forward = directions(points, false);
        let reversed: Vec<Point> = points.iter().rev().copied().collect();
        let back = directions(&reversed, false);
        let (Some(&first), Some(&last)) = (forward.first(), forward.last()) else {
            return;
        };
        out.move_to(points[0] + left(first) * self.half);
        self.side(out, points, &forward, false);
        self.cap(out, points[points.len() - 1], last);
        self.side(out, &reversed, &back, false);
        self.cap(out, points[0], -first);
        out.close_path();
    }

    fn closed(&self, out: &mut BezPath, points: &[Point]) {
        let forward = directions(points, true);
        let mut reversed: Vec<Point> = points.iter().rev().copied().collect();
        reversed.rotate_right(1);
        let back = directions(&reversed, true);
        for (points, directions) in [(points, &forward), (&reversed[..], &back)] {
            let Some(&first) = directions.first() else {
                return;
            };
            out.move_to(points[0] + left(first) * self.half);
            self.side(out, points, directions, true);
            out.close_path();
        }
    }

    /// The left edge of a polyline, from the offset of its first segment to the offset of its
    /// last one (or back to the start of a closed polyline), with joins at the vertices.
    fn side(&self, out: &mut BezPath, points: &[Point], directions: &[Vec2], closed: bool) {
        for (index, pair) in directions.windows(2).enumerate() {
            let vertex = points[index + 1];
            out.line_to(vertex + left(pair[0]) * self.half);
            self.join(out, vertex, pair[0], pair[1]);
        }
        let (Some(&first), Some(&last)) = (directions.first(), directions.last()) else {
            return;
        };
        if closed {
            out.line_to(points[0] + left(last) * self.half);
            self.join(out, points[0], last, first);
        } else {
            out.line_to(points[points.len() - 1] + left(last) * self.half);
        }
    }

    /// Joins the left edges of two segments that meet at `vertex`, ending on the edge of the
    /// outgoing segment.
    fn join(&self, out: &mut BezPath, vertex: Point, incoming: Vec2, outgoing: Vec2) {
        let cross = incoming.cross(outgoing);
        let dot = incoming.dot(outgoing);
        let end = vertex + left(outgoing) * self.half;
        if cross.abs() <= PARALLEL && dot > 0.0 {
            out.line_to(end);
            return;
        }
        if cross > PARALLEL {
            // The left edge is on the inside of a left turn: pass through the centre line.
            out.line_to(vertex);
            out.line_to(end);
            return;
        }
        match self.join {
            Join::Bevel => out.line_to(end),
            Join::Miter => {
                // The miter is 1 / sin(φ / 2) line widths long, where φ is the angle between
                // the segments: cos(θ / 2) for the turn θ.
                let cos_half_turn = ((1.0 + dot) / 2.0).max(0.0).sqrt();
                if cos_half_turn * self.miter_limit >= 1.0 && cos_half_turn > 0.0 {
                    let bisector = left(incoming) + left(outgoing);
                    let miter = bisector / bisector.hypot() * (self.half / cos_half_turn);
                    out.line_to(vertex + miter);
                }
                out.line_to(end);
            }
            Join::Round => {
                // A right turn sweeps clockwise; a reversal goes around the far side.
                let sweep = if cross.abs() <= PARALLEL {
                    -PI
                } else {
                    left(incoming)
                        .cross(left(outgoing))
                        .atan2(left(incoming).dot(left(outgoing)))
                };
                arc(out, vertex, self.half, left(incoming), sweep, end);
            }
        }
    }

    /// The cap at the end `point` of a segment running in `direction`, from its left edge to
    /// its right edge.
    fn cap(&self, out: &mut BezPath, point: Point, direction: Vec2) {
        let across = left(direction) * self.half;
        match self.cap {
            Cap::Butt => out.line_to(point - across),
            Cap::Square => {
                let along = direction * self.half;
                out.line_to(point + across + along);
                out.line_to(point - across + along);
                out.line_to(point - across);
            }
            Cap::Round => arc(out, point, self.half, left(direction), -PI, point - across),
        }
    }
}

/// The unit directions of the segments, including the closing segment of a closed polyline.
fn directions(points: &[Point], closed: bool) -> Vec<Vec2> {
    let closing = closed.then(|| (points[points.len() - 1], points[0]));
    points
        .windows(2)
        .map(|pair| (pair[0], pair[1]))
        .chain(closing)
        .map(|(from, to)| {
            let along = to - from;
            along / along.hypot()
        })
        .collect()
}

/// The unit normal to the left of a direction.
fn left(direction: Vec2) -> Vec2 {
    direction.turn_90()
}

/// A circular arc around `center` from `center + start * radius` by `sweep` radians,
/// approximated by cubic curves of at most a quarter turn. The last curve ends at `end`, the
/// exact end point the caller continues from.
fn arc(out: &mut BezPath, center: Point, radius: f64, start: Vec2, sweep: f64, end: Point) {
    let count = (sweep.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let step = sweep / count as f64;
    let handle = 4.0 / 3.0 * (step / 4.0).tan() * radius;
    let (sin, cos) = step.sin_cos();
    let mut from = start;
    for index in 0..count {
        let to = Vec2::new(from.x * cos - from.y * sin, from.x * sin + from.y * cos);
        let first = center + from * radius + from.turn_90() * handle;
        let target = if index + 1 == count {
            end
        } else {
            center + to * radius
        };
        let second = center + to * radius - to.turn_90() * handle;
        out.curve_to(first, second, target);
        from = to;
    }
}
