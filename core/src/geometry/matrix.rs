//! Single-precision transforms and bounds.
//!
//! The PDF output computes matrices and boxes in `f32`, because the numbers it writes are
//! the single-precision results rounded to three decimals. The public API takes the `f64`
//! geometry types and converts them at the border; everything behind that border uses the
//! types of this module, so a product is rounded the same way at every step.

use std::hash::{Hash, Hasher};

use crate::geometry::{Affine, BezPath, Rect};

/// A matrix `[sx ky kx sy tx ty]` in PDF coefficient order.
#[derive(Copy, Clone, PartialEq, Debug)]
pub(crate) struct Matrix {
    pub sx: f32,
    pub ky: f32,
    pub kx: f32,
    pub sy: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Default for Matrix {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Hash for Matrix {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for value in self.pdf() {
            value.to_bits().hash(state);
        }
    }
}

/// The sum of two products, accumulated in double precision.
fn mul_add_mul(a: f32, b: f32, c: f32, d: f32) -> f32 {
    (f64::from(a) * f64::from(b) + f64::from(c) * f64::from(d)) as f32
}

impl Matrix {
    pub const IDENTITY: Self = Self::from_row(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);

    pub const fn from_row(sx: f32, ky: f32, kx: f32, sy: f32, tx: f32, ty: f32) -> Self {
        Self {
            sx,
            ky,
            kx,
            sy,
            tx,
            ty,
        }
    }

    pub fn from_affine(affine: Affine) -> Self {
        let [sx, ky, kx, sy, tx, ty] = affine.as_coeffs();
        Self::from_row(
            sx as f32, ky as f32, kx as f32, sy as f32, tx as f32, ty as f32,
        )
    }

    pub fn to_affine(self) -> Affine {
        Affine::new(self.pdf().map(f64::from))
    }

    pub const fn from_translate(tx: f32, ty: f32) -> Self {
        Self::from_row(1.0, 0.0, 0.0, 1.0, tx, ty)
    }

    pub const fn from_scale(sx: f32, sy: f32) -> Self {
        Self::from_row(sx, 0.0, 0.0, sy, 0.0, 0.0)
    }

    /// A rotation by an angle in degrees.
    pub fn from_rotate(degrees: f32) -> Self {
        let radians = degrees.to_radians();
        let (sin, cos) = (radians.sin(), radians.cos());
        Self::from_row(cos, sin, -sin, cos, 0.0, 0.0)
    }

    /// A rotation by an angle in degrees around a point.
    pub fn from_rotate_at(degrees: f32, x: f32, y: f32) -> Self {
        Self::IDENTITY
            .pre_concat(Self::from_translate(x, y))
            .pre_concat(Self::from_rotate(degrees))
            .pre_concat(Self::from_translate(-x, -y))
    }

    pub const fn pdf(self) -> [f32; 6] {
        [self.sx, self.ky, self.kx, self.sy, self.tx, self.ty]
    }

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    fn has_skew(&self) -> bool {
        self.kx != 0.0 || self.ky != 0.0
    }

    fn has_scale(&self) -> bool {
        self.sx != 1.0 || self.sy != 1.0
    }

    /// `self` applied after `other`: the product `self * other`.
    pub fn pre_concat(self, other: Self) -> Self {
        concat(self, other)
    }

    /// `self` applied before `other`: the product `other * self`.
    pub fn post_concat(self, other: Self) -> Self {
        concat(other, self)
    }

    /// The inverse, if the matrix is not singular.
    pub fn invert(self) -> Option<Self> {
        if self.is_identity() {
            return Some(self);
        }
        if !self.has_skew() {
            if self.has_scale() {
                let (inv_x, inv_y) = (1.0 / self.sx, 1.0 / self.sy);
                return Some(Self::from_row(
                    inv_x,
                    0.0,
                    0.0,
                    inv_y,
                    -self.tx * inv_x,
                    -self.ty * inv_y,
                ));
            }
            return Some(Self::from_translate(-self.tx, -self.ty));
        }
        let determinant =
            f64::from(self.sx) * f64::from(self.sy) - f64::from(self.kx) * f64::from(self.ky);
        let tolerance = (1.0_f32 / 4096.0).powi(3);
        if (determinant as f32).abs() <= tolerance {
            return None;
        }
        let inverse_determinant = 1.0 / determinant;
        let cross = |a: f32, b: f32, c: f32, d: f32| {
            ((f64::from(a) * f64::from(b) - f64::from(c) * f64::from(d)) * inverse_determinant)
                as f32
        };
        let inverse = Self::from_row(
            (f64::from(self.sy) * inverse_determinant) as f32,
            (-f64::from(self.ky) * inverse_determinant) as f32,
            (-f64::from(self.kx) * inverse_determinant) as f32,
            (f64::from(self.sx) * inverse_determinant) as f32,
            cross(self.kx, self.ty, self.sy, self.tx),
            cross(self.ky, self.tx, self.sx, self.ty),
        );
        inverse
            .pdf()
            .iter()
            .all(|value| value.is_finite())
            .then_some(inverse)
    }

    /// Maps a point.
    pub fn map(&self, x: f32, y: f32) -> (f32, f32) {
        if self.is_identity() {
            (x, y)
        } else if !self.has_scale() && !self.has_skew() {
            (x + self.tx, y + self.ty)
        } else if !self.has_skew() {
            (x * self.sx + self.tx, y * self.sy + self.ty)
        } else {
            (
                x * self.sx + y * self.kx + self.tx,
                x * self.ky + y * self.sy + self.ty,
            )
        }
    }
}

// As in tiny-skia (see THIRD_PARTY_NOTICES.md).
fn concat(a: Matrix, b: Matrix) -> Matrix {
    if a.is_identity() {
        b
    } else if b.is_identity() {
        a
    } else if !a.has_skew() && !b.has_skew() {
        Matrix::from_row(
            a.sx * b.sx,
            0.0,
            0.0,
            a.sy * b.sy,
            a.sx * b.tx + a.tx,
            a.sy * b.ty + a.ty,
        )
    } else {
        Matrix::from_row(
            mul_add_mul(a.sx, b.sx, a.kx, b.ky),
            mul_add_mul(a.ky, b.sx, a.sy, b.ky),
            mul_add_mul(a.sx, b.kx, a.kx, b.sy),
            mul_add_mul(a.ky, b.kx, a.sy, b.sy),
            mul_add_mul(a.sx, b.tx, a.kx, b.ty) + a.tx,
            mul_add_mul(a.ky, b.tx, a.sy, b.ty) + a.ty,
        )
    }
}

/// An axis-aligned box in single precision; `right >= left` and `bottom >= top`.
#[derive(Copy, Clone, PartialEq, Debug)]
pub(crate) struct Bounds {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Eq for Bounds {}

impl Hash for Bounds {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for value in [self.left, self.top, self.right, self.bottom] {
            value.to_bits().hash(state);
        }
    }
}

impl Bounds {
    pub const UNIT: Self = Self::from_ltrb(0.0, 0.0, 1.0, 1.0);
    pub const EMPTY: Self = Self::from_ltrb(0.0, 0.0, 0.0, 0.0);

    pub const fn from_ltrb(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// The box of a geometry rectangle, if it is finite.
    pub fn from_rect(rect: Rect) -> Option<Self> {
        let (left, right) = (rect.x0 as f32, rect.x1 as f32);
        let (top, bottom) = (rect.y0 as f32, rect.y1 as f32);
        let ordered = (left <= right) && (top <= bottom);
        (ordered && left.is_finite() && right.is_finite() && top.is_finite() && bottom.is_finite())
            .then_some(Self::from_ltrb(left, top, right, bottom))
    }

    pub fn width(&self) -> f32 {
        self.right - self.left
    }

    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }

    pub fn expand(&mut self, other: &Self) {
        self.left = self.left.min(other.left);
        self.top = self.top.min(other.top);
        self.right = self.right.max(other.right);
        self.bottom = self.bottom.max(other.bottom);
    }

    pub fn path(&self) -> BezPath {
        let corners = [
            (self.left, self.top),
            (self.right, self.top),
            (self.right, self.bottom),
            (self.left, self.bottom),
        ];
        let mut path = BezPath::new();
        for (index, (x, y)) in corners.into_iter().enumerate() {
            let point = (f64::from(x), f64::from(y));
            if index == 0 {
                path.move_to(point);
            } else {
                path.line_to(point);
            }
        }
        path.close_path();
        path
    }

    /// The box around the transformed corners.
    pub fn transform(self, matrix: Matrix) -> Self {
        if matrix.is_identity() {
            return self;
        }
        let corners = if matrix.kx != 0.0 || matrix.ky != 0.0 {
            vec![
                (self.left, self.top),
                (self.right, self.top),
                (self.left, self.bottom),
                (self.right, self.bottom),
            ]
        } else {
            vec![(self.left, self.top), (self.right, self.bottom)]
        };
        let mut bounds: Option<Self> = None;
        for (x, y) in corners {
            let (x, y) = matrix.map(x, y);
            let point = Self::from_ltrb(x, y, x, y);
            match &mut bounds {
                Some(bounds) => bounds.expand(&point),
                None => bounds = Some(point),
            }
        }
        bounds.unwrap_or(self)
    }

    /// The `[left top right bottom]` rectangle the writer takes. The right and bottom edges
    /// are `left + width` and `top + height` in single precision.
    pub fn pdf_rect(&self) -> crate::pdf::writer::Rect {
        crate::pdf::writer::Rect::new(
            self.left,
            self.top,
            self.left + self.width(),
            self.top + self.height(),
        )
    }
}

/// Hashes the bit patterns of the coefficients of a transform.
pub(crate) fn hash_affine<H: Hasher>(affine: &Affine, state: &mut H) {
    for value in affine.as_coeffs() {
        value.to_bits().hash(state);
    }
}
