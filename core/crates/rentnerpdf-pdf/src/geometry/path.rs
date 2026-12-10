use std::fmt::Write;

use super::{Affine, CubicBez, Line, Point, QuadBez, Rect, Vec2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathEl {
    MoveTo(Point),
    LineTo(Point),
    QuadTo(Point, Point),
    CurveTo(Point, Point, Point),
    ClosePath,
}

impl PathEl {
    fn points(&self) -> impl Iterator<Item = Point> {
        let points = match *self {
            Self::MoveTo(p) | Self::LineTo(p) => [Some(p), None, None],
            Self::QuadTo(a, b) => [Some(a), Some(b), None],
            Self::CurveTo(a, b, c) => [Some(a), Some(b), Some(c)],
            Self::ClosePath => [None; 3],
        };
        points.into_iter().flatten()
    }

    pub fn is_finite(&self) -> bool {
        self.points().all(Point::is_finite)
    }
}

impl std::ops::Mul<PathEl> for Affine {
    type Output = PathEl;

    fn mul(self, element: PathEl) -> PathEl {
        match element {
            PathEl::MoveTo(p) => PathEl::MoveTo(self * p),
            PathEl::LineTo(p) => PathEl::LineTo(self * p),
            PathEl::QuadTo(a, b) => PathEl::QuadTo(self * a, self * b),
            PathEl::CurveTo(a, b, c) => PathEl::CurveTo(self * a, self * b, self * c),
            PathEl::ClosePath => PathEl::ClosePath,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BezPath(Vec<PathEl>);

impl BezPath {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    pub fn from_vec(elements: Vec<PathEl>) -> Self {
        Self(elements)
    }

    pub fn elements(&self) -> &[PathEl] {
        &self.0
    }

    pub fn iter(&self) -> std::iter::Copied<std::slice::Iter<'_, PathEl>> {
        self.0.iter().copied()
    }

    pub fn push(&mut self, element: PathEl) {
        self.0.push(element);
    }

    pub fn pop(&mut self) -> Option<PathEl> {
        self.0.pop()
    }

    pub fn truncate(&mut self, len: usize) {
        self.0.truncate(len);
    }

    pub fn move_to(&mut self, point: impl Into<Point>) {
        self.push(PathEl::MoveTo(point.into()));
    }

    pub fn line_to(&mut self, point: impl Into<Point>) {
        self.push(PathEl::LineTo(point.into()));
    }

    pub fn quad_to(&mut self, control: impl Into<Point>, end: impl Into<Point>) {
        self.push(PathEl::QuadTo(control.into(), end.into()));
    }

    pub fn curve_to(
        &mut self,
        first: impl Into<Point>,
        second: impl Into<Point>,
        end: impl Into<Point>,
    ) {
        self.push(PathEl::CurveTo(first.into(), second.into(), end.into()));
    }

    pub fn close_path(&mut self) {
        self.push(PathEl::ClosePath);
    }

    pub fn is_empty(&self) -> bool {
        self.0
            .iter()
            .all(|element| matches!(element, PathEl::MoveTo(_) | PathEl::ClosePath))
    }

    pub fn is_finite(&self) -> bool {
        self.0.iter().all(PathEl::is_finite)
    }

    pub fn apply_affine(&mut self, transform: Affine) {
        for element in &mut self.0 {
            *element = transform * *element;
        }
    }

    pub fn control_box(&self) -> Rect {
        let mut points = self.0.iter().flat_map(PathEl::points);
        points.next().map_or(Rect::ZERO, |first| {
            points.fold(Rect::from_points(first, first), |bounds, point| {
                bounds.union_pt(point)
            })
        })
    }

    pub fn to_svg(&self) -> String {
        let mut svg = String::new();
        for element in self.iter() {
            if !svg.is_empty() {
                svg.push(' ');
            }
            // Writing to a String is infallible.
            let _ = match element {
                PathEl::MoveTo(p) => write!(svg, "M{} {}", p.x, p.y),
                PathEl::LineTo(p) => write!(svg, "L{} {}", p.x, p.y),
                PathEl::QuadTo(a, b) => write!(svg, "Q{} {} {} {}", a.x, a.y, b.x, b.y),
                PathEl::CurveTo(a, b, c) => {
                    write!(svg, "C{} {} {} {} {} {}", a.x, a.y, b.x, b.y, c.x, c.y)
                }
                PathEl::ClosePath => svg.write_char('Z'),
            };
        }
        svg
    }

    pub fn segments(&self) -> impl Iterator<Item = PathSeg> + '_ {
        segments(self)
    }
}

impl Extend<PathEl> for BezPath {
    fn extend<T: IntoIterator<Item = PathEl>>(&mut self, elements: T) {
        self.0.extend(elements);
    }
}

impl FromIterator<PathEl> for BezPath {
    fn from_iter<T: IntoIterator<Item = PathEl>>(elements: T) -> Self {
        Self(elements.into_iter().collect())
    }
}

impl<'a> IntoIterator for &'a BezPath {
    type Item = PathEl;
    type IntoIter = std::iter::Copied<std::slice::Iter<'a, PathEl>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl IntoIterator for BezPath {
    type Item = PathEl;
    type IntoIter = std::vec::IntoIter<PathEl>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl std::ops::Mul<&BezPath> for Affine {
    type Output = BezPath;

    fn mul(self, path: &BezPath) -> BezPath {
        path.iter().map(|element| self * element).collect()
    }
}

impl std::ops::Mul<BezPath> for Affine {
    type Output = BezPath;

    fn mul(self, mut path: BezPath) -> BezPath {
        path.apply_affine(self);
        path
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathSeg {
    Line(Line),
    Quad(QuadBez),
    Cubic(CubicBez),
}

impl PathSeg {
    fn bounds(self) -> Rect {
        match self {
            Self::Line(line) => line.bounds(),
            Self::Quad(quad) => quad.bounds(),
            Self::Cubic(cubic) => cubic.bounds(),
        }
    }
}

pub fn segments(elements: impl IntoIterator<Item = PathEl>) -> impl Iterator<Item = PathSeg> {
    let mut origin = None;
    let mut current = None;
    elements.into_iter().filter_map(move |element| {
        let mut advance = |point| {
            origin.get_or_insert(point);
            current.replace(point)
        };
        match element {
            PathEl::MoveTo(point) => {
                origin = Some(point);
                current = Some(point);
                None
            }
            PathEl::LineTo(end) => advance(end).map(|start| PathSeg::Line(Line::new(start, end))),
            PathEl::QuadTo(control, end) => {
                advance(end).map(|start| PathSeg::Quad(QuadBez::new(start, control, end)))
            }
            PathEl::CurveTo(first, second, end) => {
                advance(end).map(|start| PathSeg::Cubic(CubicBez::new(start, first, second, end)))
            }
            PathEl::ClosePath => {
                let end = origin?;
                let start = current.replace(end)?;
                (start != end).then(|| PathSeg::Line(Line::new(start, end)))
            }
        }
    })
}

pub trait Shape {
    type PathElementsIter<'a>: Iterator<Item = PathEl> + 'a
    where
        Self: 'a;

    fn path_elements(&self, tolerance: f64) -> Self::PathElementsIter<'_>;

    fn to_path(&self, tolerance: f64) -> BezPath {
        self.path_elements(tolerance).collect()
    }

    fn into_path(self, tolerance: f64) -> BezPath
    where
        Self: Sized,
    {
        self.to_path(tolerance)
    }

    fn bounding_box(&self) -> Rect;
}

impl Shape for BezPath {
    type PathElementsIter<'a> = std::iter::Copied<std::slice::Iter<'a, PathEl>>;

    fn path_elements(&self, _tolerance: f64) -> Self::PathElementsIter<'_> {
        self.iter()
    }

    fn to_path(&self, _tolerance: f64) -> BezPath {
        self.clone()
    }

    fn into_path(self, _tolerance: f64) -> BezPath {
        self
    }

    fn bounding_box(&self) -> Rect {
        self.segments()
            .map(PathSeg::bounds)
            .reduce(|a, b| a.union(b))
            .unwrap_or(Rect::ZERO)
    }
}

impl Shape for CubicBez {
    type PathElementsIter<'a> = std::array::IntoIter<PathEl, 2>;

    fn path_elements(&self, _tolerance: f64) -> Self::PathElementsIter<'_> {
        [
            PathEl::MoveTo(self.p0),
            PathEl::CurveTo(self.p1, self.p2, self.p3),
        ]
        .into_iter()
    }

    fn bounding_box(&self) -> Rect {
        self.bounds()
    }
}

impl Shape for Rect {
    type PathElementsIter<'a> = std::array::IntoIter<PathEl, 5>;

    fn path_elements(&self, _tolerance: f64) -> Self::PathElementsIter<'_> {
        [
            PathEl::MoveTo(self.origin()),
            PathEl::LineTo(Point::new(self.x1, self.y0)),
            PathEl::LineTo(Point::new(self.x1, self.y1)),
            PathEl::LineTo(Point::new(self.x0, self.y1)),
            PathEl::ClosePath,
        ]
        .into_iter()
    }

    fn bounding_box(&self) -> Rect {
        self.abs()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle([Point; 3]);

impl Triangle {
    pub fn new(a: impl Into<Point>, b: impl Into<Point>, c: impl Into<Point>) -> Self {
        Self([a.into(), b.into(), c.into()])
    }

    pub fn centroid(&self) -> Point {
        let [a, b, c] = self.0;
        a + ((b - a) + (c - a)) / 3.0
    }

    pub fn winding(&self, point: Point) -> i32 {
        let [a, b, c] = self.0;
        [(a, b), (b, c), (c, a)]
            .into_iter()
            .map(|(start, end)| {
                let cross = (end - start).cross(point - start);
                if start.y <= point.y && point.y < end.y && cross > 0.0 {
                    1
                } else if end.y <= point.y && point.y < start.y && cross < 0.0 {
                    -1
                } else {
                    0
                }
            })
            .sum()
    }
}

impl Shape for Triangle {
    type PathElementsIter<'a> = std::array::IntoIter<PathEl, 4>;

    fn path_elements(&self, _tolerance: f64) -> Self::PathElementsIter<'_> {
        let [a, b, c] = self.0;
        [
            PathEl::MoveTo(a),
            PathEl::LineTo(b),
            PathEl::LineTo(c),
            PathEl::ClosePath,
        ]
        .into_iter()
    }

    fn bounding_box(&self) -> Rect {
        let [a, b, c] = self.0;
        Rect::from_points(a, b).union_pt(c)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub center: Point,
    pub radius: f64,
}

impl Circle {
    pub fn new(center: impl Into<Point>, radius: f64) -> Self {
        Self {
            center: center.into(),
            radius,
        }
    }

    pub fn contains(&self, point: Point) -> bool {
        self.center.distance_squared(point) < self.radius * self.radius
    }
}

impl Shape for Circle {
    type PathElementsIter<'a> = CirclePath;

    fn path_elements(&self, tolerance: f64) -> CirclePath {
        let mut count = 4;
        let radius = self.radius.abs();
        loop {
            let step = std::f64::consts::TAU / f64::from(count);
            let handle = 4.0 / 3.0 * (step / 4.0).tan();
            let start = Vec2::new(1.0, 0.0);
            let end = unit_circle(step);
            let first = start + handle * start.turn_90();
            let last = end - handle * end.turn_90();
            let third_difference = end - 3.0 * last + 3.0 * first - start;
            // The squared radial error has a double zero at each endpoint
            // and the midpoint. Its peak is |third_difference|^2 / 432.
            let error = radius * third_difference.hypot2() / 864.0;
            if error <= tolerance || count >= 4096 || !error.is_finite() {
                return CirclePath {
                    circle: *self,
                    index: 0,
                    count,
                    step,
                    handle,
                };
            }
            count *= 2;
        }
    }

    fn bounding_box(&self) -> Rect {
        let radius = self.radius.abs();
        Rect::new(
            self.center.x - radius,
            self.center.y - radius,
            self.center.x + radius,
            self.center.y + radius,
        )
    }
}

pub struct CirclePath {
    circle: Circle,
    index: u32,
    count: u32,
    step: f64,
    handle: f64,
}

impl Iterator for CirclePath {
    type Item = PathEl;

    fn next(&mut self) -> Option<PathEl> {
        let start = Vec2::new(1.0, 0.0);
        let to_point = |direction: Vec2| self.circle.center + self.circle.radius * direction;
        let element = match self.index {
            0 => PathEl::MoveTo(to_point(start)),
            index if index <= self.count => {
                let from = unit_circle(f64::from(index - 1) * self.step);
                let to = if index == self.count {
                    start
                } else {
                    unit_circle(f64::from(index) * self.step)
                };
                PathEl::CurveTo(
                    to_point(from + self.handle * from.turn_90()),
                    to_point(to - self.handle * to.turn_90()),
                    to_point(to),
                )
            }
            index if index == self.count + 1 => PathEl::ClosePath,
            _ => return None,
        };
        self.index += 1;
        Some(element)
    }
}

fn unit_circle(angle: f64) -> Vec2 {
    let (sin, cos) = angle.sin_cos();
    Vec2::new(cos, sin)
}
