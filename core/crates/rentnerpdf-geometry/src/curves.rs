use crate::{Point, Rect};

pub trait ParamCurve {
    fn eval(&self, t: f64) -> Point;
}

pub trait ParamCurveNearest {
    fn nearest(&self, point: Point, accuracy: f64) -> Nearest;
}

pub struct Nearest {
    pub distance_sq: f64,
    pub t: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub p0: Point,
    pub p1: Point,
}

impl Line {
    pub fn new(p0: impl Into<Point>, p1: impl Into<Point>) -> Self {
        Self {
            p0: p0.into(),
            p1: p1.into(),
        }
    }

    pub(crate) fn bounds(self) -> Rect {
        Rect::from_points(self.p0, self.p1)
    }
}

impl ParamCurve for Line {
    fn eval(&self, t: f64) -> Point {
        self.p0.lerp(self.p1, t)
    }
}

impl ParamCurveNearest for Line {
    fn nearest(&self, point: Point, _accuracy: f64) -> Nearest {
        let direction = self.p1 - self.p0;
        let length_sq = direction.hypot2();
        let t = if length_sq > 0.0 {
            ((point - self.p0).dot(direction) / length_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        Nearest {
            distance_sq: self.eval(t).distance_squared(point),
            t,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuadBez {
    pub p0: Point,
    pub p1: Point,
    pub p2: Point,
}

impl QuadBez {
    pub fn new(p0: impl Into<Point>, p1: impl Into<Point>, p2: impl Into<Point>) -> Self {
        Self {
            p0: p0.into(),
            p1: p1.into(),
            p2: p2.into(),
        }
    }

    pub(crate) fn bounds(self) -> Rect {
        let first = self.p1 - self.p0;
        let last = self.p2 - self.p1;
        let mut bounds = Rect::from_points(self.p0, self.p2);
        for (start, end) in [(first.x, last.x), (first.y, last.y)] {
            if let Some(t) = unit_root(start / (start - end)) {
                bounds = bounds.union_pt(self.eval(t));
            }
        }
        bounds
    }
}

impl ParamCurve for QuadBez {
    fn eval(&self, t: f64) -> Point {
        let left = self.p0.lerp(self.p1, t);
        let right = self.p1.lerp(self.p2, t);
        left.lerp(right, t)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubicBez {
    pub p0: Point,
    pub p1: Point,
    pub p2: Point,
    pub p3: Point,
}

impl CubicBez {
    pub fn new(
        p0: impl Into<Point>,
        p1: impl Into<Point>,
        p2: impl Into<Point>,
        p3: impl Into<Point>,
    ) -> Self {
        Self {
            p0: p0.into(),
            p1: p1.into(),
            p2: p2.into(),
            p3: p3.into(),
        }
    }

    fn split(self, t: f64) -> (Self, Self) {
        let a = self.p0.lerp(self.p1, t);
        let b = self.p1.lerp(self.p2, t);
        let c = self.p2.lerp(self.p3, t);
        let left = a.lerp(b, t);
        let right = b.lerp(c, t);
        let middle = left.lerp(right, t);
        (
            Self::new(self.p0, a, left, middle),
            Self::new(middle, right, c, self.p3),
        )
    }

    /// The quadratic through each subcurve's start, midpoint and end. Its
    /// maximum deviation scales with the cube of the parameter interval.
    pub fn to_quads(self, accuracy: f64) -> impl Iterator<Item = (f64, f64, QuadBez)> {
        let third_difference =
            (self.p3 - self.p2) - 2.0 * (self.p2 - self.p1) + (self.p1 - self.p0);
        // The difference from the midpoint-matched quadratic is the third
        // difference times t*(t - 1/2)*(t - 1), whose peak is 1/(12*sqrt(3)).
        let deviation = third_difference.hypot() / (12.0 * 3.0_f64.sqrt());
        let count = (deviation / accuracy.max(f64::MIN_POSITIVE))
            .cbrt()
            .ceil()
            .clamp(1.0, 4096.0) as u32;
        let mut remaining = self;
        (0..count).map(move |index| {
            let segment = if index + 1 == count {
                remaining
            } else {
                let (head, tail) = remaining.split(1.0 / f64::from(count - index));
                remaining = tail;
                head
            };
            let midpoint = segment.eval(0.5);
            let control = midpoint + (midpoint - segment.p0.midpoint(segment.p3));
            let start = f64::from(index) / f64::from(count);
            let end = f64::from(index + 1) / f64::from(count);
            (start, end, QuadBez::new(segment.p0, control, segment.p3))
        })
    }

    pub(crate) fn bounds(self) -> Rect {
        let first = self.p1 - self.p0;
        let middle = self.p2 - self.p1;
        let last = self.p3 - self.p2;
        let mut bounds = Rect::from_points(self.p0, self.p3);
        for (d0, d1, d2) in [(first.x, middle.x, last.x), (first.y, middle.y, last.y)] {
            for t in derivative_roots(d0, d1, d2).into_iter().flatten() {
                bounds = bounds.union_pt(self.eval(t));
            }
        }
        bounds
    }
}

impl ParamCurve for CubicBez {
    fn eval(&self, t: f64) -> Point {
        let left = self.p0.lerp(self.p1, t);
        let middle = self.p1.lerp(self.p2, t);
        let right = self.p2.lerp(self.p3, t);
        left.lerp(middle, t).lerp(middle.lerp(right, t), t)
    }
}

fn unit_root(t: f64) -> Option<f64> {
    (0.0 < t && t < 1.0).then_some(t)
}

fn derivative_roots(d0: f64, d1: f64, d2: f64) -> [Option<f64>; 2] {
    let scale = d0.abs().max(d1.abs()).max(d2.abs());
    if scale == 0.0 || !scale.is_finite() {
        return [None, None];
    }
    let c = d0 / scale;
    let middle = d1 / scale;
    let a = c - 2.0 * middle + d2 / scale;
    let b = 2.0 * (middle - c);
    if a == 0.0 {
        return [unit_root(-c / b), None];
    }
    let discriminant = b * b - 4.0 * a * c;
    if discriminant <= 0.0 {
        return [None, None];
    }
    // Use the root whose numerator adds magnitudes, then Vieta for the other.
    let numerator = -0.5 * (b + discriminant.sqrt().copysign(b));
    [unit_root(numerator / a), unit_root(c / numerator)]
}
