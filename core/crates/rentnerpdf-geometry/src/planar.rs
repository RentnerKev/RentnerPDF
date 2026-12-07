use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const ZERO: Self = Self::new(0.0, 0.0);

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub const fn to_vec2(self) -> Vec2 {
        Vec2::new(self.x, self.y)
    }

    pub fn lerp(self, other: Self, t: f64) -> Self {
        self + (other - self) * t
    }

    pub fn midpoint(self, other: Self) -> Self {
        self.lerp(other, 0.5)
    }

    pub fn distance(self, other: Self) -> f64 {
        (self - other).hypot()
    }

    pub fn distance_squared(self, other: Self) -> f64 {
        (self - other).hypot2()
    }

    pub const fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub const fn is_nan(self) -> bool {
        self.x.is_nan() || self.y.is_nan()
    }
}

impl From<(f64, f64)> for Point {
    fn from((x, y): (f64, f64)) -> Self {
        Self::new(x, y)
    }
}

impl From<(f32, f32)> for Point {
    fn from((x, y): (f32, f32)) -> Self {
        Self::new(f64::from(x), f64::from(y))
    }
}

impl Add<Vec2> for Point {
    type Output = Self;

    fn add(self, delta: Vec2) -> Self {
        Self::new(self.x + delta.x, self.y + delta.y)
    }
}

impl AddAssign<Vec2> for Point {
    fn add_assign(&mut self, delta: Vec2) {
        *self = *self + delta;
    }
}

impl Sub<Vec2> for Point {
    type Output = Self;

    fn sub(self, delta: Vec2) -> Self {
        self + -delta
    }
}

impl SubAssign<Vec2> for Point {
    fn sub_assign(&mut self, delta: Vec2) {
        *self = *self - delta;
    }
}

impl Sub for Point {
    type Output = Vec2;

    fn sub(self, other: Self) -> Vec2 {
        Vec2::new(self.x - other.x, self.y - other.y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const ZERO: Self = Self::new(0.0, 0.0);

    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub const fn to_point(self) -> Point {
        Point::new(self.x, self.y)
    }

    pub const fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    pub const fn cross(self, other: Self) -> f64 {
        self.x * other.y - self.y * other.x
    }

    pub fn hypot(self) -> f64 {
        self.x.hypot(self.y)
    }

    pub fn length(self) -> f64 {
        self.hypot()
    }

    pub const fn hypot2(self) -> f64 {
        self.dot(self)
    }

    pub fn lerp(self, other: Self, t: f64) -> Self {
        self + (other - self) * t
    }

    pub const fn turn_90(self) -> Self {
        Self::new(-self.y, self.x)
    }
}

impl From<(f64, f64)> for Vec2 {
    fn from((x, y): (f64, f64)) -> Self {
        Self::new(x, y)
    }
}

impl Add for Vec2 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl AddAssign for Vec2 {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for Vec2 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl SubAssign for Vec2 {
    fn sub_assign(&mut self, other: Self) {
        *self = *self - other;
    }
}

impl Neg for Vec2 {
    type Output = Self;

    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

impl Mul<f64> for Vec2 {
    type Output = Self;

    fn mul(self, factor: f64) -> Self {
        Self::new(factor * self.x, factor * self.y)
    }
}

impl Mul<Vec2> for f64 {
    type Output = Vec2;

    fn mul(self, vector: Vec2) -> Vec2 {
        vector * self
    }
}

impl Div<f64> for Vec2 {
    type Output = Self;

    fn div(self, divisor: f64) -> Self {
        Self::new(self.x / divisor, self.y / divisor)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

impl From<(f64, f64)> for Size {
    fn from((width, height): (f64, f64)) -> Self {
        Self::new(width, height)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Rect {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0, 0.0);

    pub const fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Self {
        Self { x0, y0, x1, y1 }
    }

    pub fn from_points(first: impl Into<Point>, second: impl Into<Point>) -> Self {
        let first = first.into();
        let second = second.into();
        Self::new(first.x, first.y, second.x, second.y).abs()
    }

    pub fn from_origin_size(origin: impl Into<Point>, size: impl Into<Size>) -> Self {
        let origin = origin.into();
        let size = size.into();
        Self::from_points(origin, origin + Vec2::new(size.width, size.height))
    }

    pub const fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    pub const fn height(&self) -> f64 {
        self.y1 - self.y0
    }

    pub const fn min_x(&self) -> f64 {
        self.x0.min(self.x1)
    }

    pub const fn min_y(&self) -> f64 {
        self.y0.min(self.y1)
    }

    pub const fn max_x(&self) -> f64 {
        self.x0.max(self.x1)
    }

    pub const fn max_y(&self) -> f64 {
        self.y0.max(self.y1)
    }

    pub const fn origin(&self) -> Point {
        Point::new(self.x0, self.y0)
    }

    pub const fn size(&self) -> Size {
        Size::new(self.width(), self.height())
    }

    pub fn center(&self) -> Point {
        self.origin().midpoint(Point::new(self.x1, self.y1))
    }

    pub const fn is_finite(&self) -> bool {
        self.origin().is_finite() && Point::new(self.x1, self.y1).is_finite()
    }

    pub const fn is_zero_area(&self) -> bool {
        self.x0 == self.x1 || self.y0 == self.y1
    }

    pub const fn contains_rect(&self, other: Self) -> bool {
        self.x0 <= other.x0 && self.y0 <= other.y0 && other.x1 <= self.x1 && other.y1 <= self.y1
    }

    pub fn contains(&self, point: impl Into<Point>) -> bool {
        let point = point.into();
        self.x0 <= point.x && point.x < self.x1 && self.y0 <= point.y && point.y < self.y1
    }

    pub const fn union(&self, other: Self) -> Self {
        Self::new(
            self.x0.min(other.x0),
            self.y0.min(other.y0),
            self.x1.max(other.x1),
            self.y1.max(other.y1),
        )
    }

    pub fn union_pt(&self, point: impl Into<Point>) -> Self {
        let point = point.into();
        self.union(Self::new(point.x, point.y, point.x, point.y))
    }

    pub const fn intersect(&self, other: Self) -> Self {
        let left = self.x0.max(other.x0);
        let top = self.y0.max(other.y0);
        Self::new(
            left,
            top,
            self.x1.min(other.x1).max(left),
            self.y1.min(other.y1).max(top),
        )
    }

    pub const fn overlaps(&self, other: Self) -> bool {
        self.x0 <= other.x1 && self.x1 >= other.x0 && self.y0 <= other.y1 && self.y1 >= other.y0
    }

    pub const fn abs(&self) -> Self {
        Self::new(
            self.x0.min(self.x1),
            self.y0.min(self.y1),
            self.x0.max(self.x1),
            self.y0.max(self.y1),
        )
    }

    pub const fn inflate(&self, x: f64, y: f64) -> Self {
        Self::new(self.x0 - x, self.y0 - y, self.x1 + x, self.y1 + y)
    }

    pub fn expand(self) -> Self {
        let bounds = self.abs();
        let lower = bounds.origin();
        let upper = Point::new(bounds.x1, bounds.y1);
        let expanded = Self::new(
            lower.x.floor(),
            lower.y.floor(),
            upper.x.ceil(),
            upper.y.ceil(),
        );
        let (x0, x1) = if self.width() < 0.0 {
            (expanded.x1, expanded.x0)
        } else {
            (expanded.x0, expanded.x1)
        };
        let (y0, y1) = if self.height() < 0.0 {
            (expanded.y1, expanded.y0)
        } else {
            (expanded.y0, expanded.y1)
        };
        Self::new(x0, y0, x1, y1)
    }
}

impl Add<Vec2> for Rect {
    type Output = Self;

    fn add(self, offset: Vec2) -> Self {
        Self::new(
            self.x0 + offset.x,
            self.y0 + offset.y,
            self.x1 + offset.x,
            self.y1 + offset.y,
        )
    }
}

impl Sub<Vec2> for Rect {
    type Output = Self;

    fn sub(self, offset: Vec2) -> Self {
        self + -offset
    }
}

/// A two-dimensional affine transformation in PDF coefficient order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine([f64; 6]);

impl Affine {
    pub const IDENTITY: Self = Self::scale(1.0);

    pub const fn new(coefficients: [f64; 6]) -> Self {
        Self(coefficients)
    }

    pub const fn as_coeffs(self) -> [f64; 6] {
        self.0
    }

    pub const fn scale(factor: f64) -> Self {
        Self::scale_non_uniform(factor, factor)
    }

    pub const fn scale_non_uniform(x: f64, y: f64) -> Self {
        Self::new([x, 0.0, 0.0, y, 0.0, 0.0])
    }

    pub fn translate(delta: impl Into<Vec2>) -> Self {
        let delta = delta.into();
        Self::new([1.0, 0.0, 0.0, 1.0, delta.x, delta.y])
    }

    pub fn rotate(angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self::new([cos, sin, -sin, cos, 0.0, 0.0])
    }

    pub const fn translation(self) -> Vec2 {
        Vec2::new(self.0[4], self.0[5])
    }

    pub const fn with_translation(mut self, offset: Vec2) -> Self {
        self.0[4] = offset.x;
        self.0[5] = offset.y;
        self
    }

    pub fn pre_translate(self, delta: Vec2) -> Self {
        self * Self::translate(delta)
    }

    pub fn then_translate(self, delta: Vec2) -> Self {
        self.with_translation(self.translation() + delta)
    }

    pub fn then_scale(self, factor: f64) -> Self {
        Self::scale(factor) * self
    }

    pub fn then_scale_non_uniform(self, x: f64, y: f64) -> Self {
        Self::scale_non_uniform(x, y) * self
    }

    pub const fn determinant(self) -> f64 {
        let [a, b, c, d, _, _] = self.0;
        a * d - b * c
    }

    pub fn inverse(self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let divisor = self.determinant();
        Self::new([
            d / divisor,
            -b / divisor,
            -c / divisor,
            a / divisor,
            (c * f - d * e) / divisor,
            (b * e - a * f) / divisor,
        ])
    }

    pub fn is_finite(&self) -> bool {
        self.0.iter().all(|coefficient| coefficient.is_finite())
    }

    pub fn transform_rect_bbox(self, rect: Rect) -> Rect {
        let a = self * rect.origin();
        let b = self * Point::new(rect.x1, rect.y1);
        Rect::from_points(a, b)
            .union_pt(self * Point::new(rect.x0, rect.y1))
            .union_pt(self * Point::new(rect.x1, rect.y0))
    }
}

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mul<Point> for Affine {
    type Output = Point;

    fn mul(self, point: Point) -> Point {
        let [a, b, c, d, e, f] = self.0;
        Point::new(a * point.x + c * point.y + e, b * point.x + d * point.y + f)
    }
}

impl Mul for Affine {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self {
        let [a, b, c, d, e, f] = self.0;
        let [g, h, i, j, k, l] = rhs.0;
        Self::new([
            a * g + c * h,
            b * g + d * h,
            a * i + c * j,
            b * i + d * j,
            a * k + c * l + e,
            b * k + d * l + f,
        ])
    }
}

impl MulAssign for Affine {
    fn mul_assign(&mut self, rhs: Self) {
        *self = *self * rhs;
    }
}
