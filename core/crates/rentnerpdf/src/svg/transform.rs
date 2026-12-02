//! Affine transforms: the `transform` attribute, viewBox mapping and the
//! arithmetic the converter needs.
//!
//! Rotations and skews use [`sin_cos_degrees`], a polynomial of basic
//! arithmetic instead of the platform's math library, so native and
//! WebAssembly builds compute the same bits (the C libraries' `sin` and
//! `cos` may differ in the last place).

use super::number::Scanner;
use crate::display::Affine;

/// `[a b c d e f]` in `f64`: `(x, y)` maps to `(a·x + c·y + e, b·x + d·y + f)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Matrix {
    pub(super) a: f64,
    pub(super) b: f64,
    pub(super) c: f64,
    pub(super) d: f64,
    pub(super) e: f64,
    pub(super) f: f64,
}

impl Matrix {
    pub(super) const IDENTITY: Self = Self::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);

    pub(super) const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> Self {
        Self { a, b, c, d, e, f }
    }

    pub(super) const fn translate(x: f64, y: f64) -> Self {
        Self::new(1.0, 0.0, 0.0, 1.0, x, y)
    }

    pub(super) const fn scale(x: f64, y: f64) -> Self {
        Self::new(x, 0.0, 0.0, y, 0.0, 0.0)
    }

    /// Maps the unit square to the rectangle `(x, y, width, height)`, as
    /// `objectBoundingBox` units do.
    pub(super) const fn from_box(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self::new(width, 0.0, 0.0, height, x, y)
    }

    fn rotate(degrees: f64) -> Self {
        let (sin, cos) = sin_cos_degrees(degrees);
        Self::new(cos, sin, -sin, cos, 0.0, 0.0)
    }

    /// `self` applied after `inner`: the transform of a child (`inner`)
    /// inside a parent (`self`).
    #[must_use]
    pub(super) fn then(self, inner: Self) -> Self {
        Self::new(
            self.a * inner.a + self.c * inner.b,
            self.b * inner.a + self.d * inner.b,
            self.a * inner.c + self.c * inner.d,
            self.b * inner.c + self.d * inner.d,
            self.a * inner.e + self.c * inner.f + self.e,
            self.b * inner.e + self.d * inner.f + self.f,
        )
    }

    pub(super) fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    pub(super) fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// Whether the transform keeps areas (a singular one collapses them to
    /// a line or point, so nothing it transforms is visible) and is finite.
    pub(super) fn is_invertible(&self) -> bool {
        let determinant = self.a * self.d - self.b * self.c;
        determinant.is_normal()
            && [self.a, self.b, self.c, self.d, self.e, self.f]
                .iter()
                .all(|value| value.is_finite())
    }

    pub(super) fn to_affine(self) -> Option<Affine> {
        let values = [self.a, self.b, self.c, self.d, self.e, self.f].map(|value| value as f32);
        values
            .iter()
            .all(|value| value.is_finite())
            .then_some(Affine(values))
    }
}

/// The `transform` attribute; `None` for invalid values (the element is
/// then drawn untransformed, as browsers do).
pub(super) fn parse_transform(text: &str) -> Option<Matrix> {
    let mut scanner = Scanner::new(text);
    let mut matrix = Matrix::IDENTITY;
    scanner.skip_spaces();
    while !scanner.is_end() {
        let rest = scanner.rest();
        let open = rest.find('(')?;
        let name = rest.get(..open)?.trim();
        for _ in 0..=open {
            scanner.advance();
        }
        let mut values = Vec::with_capacity(6);
        scanner.skip_spaces();
        while let Some(value) = scanner.number() {
            values.push(value);
            if values.len() > 6 {
                return None;
            }
            scanner.skip_separator();
        }
        if !scanner.eat(b')') {
            return None;
        }
        let value = |index: usize| values.get(index).copied();
        let step = match (name, values.len()) {
            ("matrix", 6) => Matrix::new(
                value(0)?,
                value(1)?,
                value(2)?,
                value(3)?,
                value(4)?,
                value(5)?,
            ),
            ("translate", 1) => Matrix::translate(value(0)?, 0.0),
            ("translate", 2) => Matrix::translate(value(0)?, value(1)?),
            ("scale", 1) => Matrix::scale(value(0)?, value(0)?),
            ("scale", 2) => Matrix::scale(value(0)?, value(1)?),
            ("rotate", 1) => Matrix::rotate(value(0)?),
            ("rotate", 3) => {
                let (x, y) = (value(1)?, value(2)?);
                Matrix::translate(x, y)
                    .then(Matrix::rotate(value(0)?))
                    .then(Matrix::translate(-x, -y))
            }
            ("skewX", 1) => Matrix::new(1.0, 0.0, tan_degrees(value(0)?)?, 1.0, 0.0, 0.0),
            ("skewY", 1) => Matrix::new(1.0, tan_degrees(value(0)?)?, 0.0, 1.0, 0.0, 0.0),
            _ => return None,
        };
        matrix = matrix.then(step);
        scanner.skip_separator();
    }
    Some(matrix)
}

fn tan_degrees(degrees: f64) -> Option<f64> {
    let (sin, cos) = sin_cos_degrees(degrees);
    // 90° and 270° have no tangent.
    (cos.abs() > 1e-12).then(|| sin / cos)
}

/// Sine and cosine of an angle in degrees, exact at multiples of 90° and
/// within a few units in the last place elsewhere, computed with basic
/// arithmetic only (bit-identical on every IEEE 754 platform).
pub(super) fn sin_cos_degrees(degrees: f64) -> (f64, f64) {
    if !degrees.is_finite() {
        return (0.0, 1.0);
    }
    let turn = degrees.rem_euclid(360.0);
    // The nearest multiple of 90° and the rest in `-45..=45`.
    let quadrant = (turn / 90.0).round();
    let rest = turn - quadrant * 90.0;
    let x = rest * (std::f64::consts::PI / 180.0);
    let (sin, cos) = if rest == 0.0 {
        (0.0, 1.0)
    } else {
        (sin_series(x), cos_series(x))
    };
    match quadrant as u8 % 4 {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

/// Taylor series for `|x| <= π/4`, to the term below `f64` precision.
fn sin_series(x: f64) -> f64 {
    let x2 = x * x;
    let mut term = x;
    let mut sum = x;
    for n in 1..=10_u32 {
        let k = f64::from(2 * n * (2 * n + 1));
        term *= -x2 / k;
        sum += term;
    }
    sum
}

fn cos_series(x: f64) -> f64 {
    let x2 = x * x;
    let mut term = 1.0;
    let mut sum = 1.0;
    for n in 1..=10_u32 {
        let k = f64::from((2 * n - 1) * (2 * n));
        term *= -x2 / k;
        sum += term;
    }
    sum
}

/// `preserveAspectRatio`: how a viewBox fits a viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AspectRatio {
    /// `None` stretches (`none`), otherwise the alignment of each axis
    /// (`0.0` min, `0.5` mid, `1.0` max).
    pub(crate) align: Option<(f64, f64)>,
    pub(crate) slice: bool,
}

impl Default for AspectRatio {
    fn default() -> Self {
        Self {
            align: Some((0.5, 0.5)),
            slice: false,
        }
    }
}

/// `preserveAspectRatio`; invalid values give the default
/// `xMidYMid meet`.
pub(super) fn parse_aspect_ratio(value: Option<&str>) -> AspectRatio {
    let Some(value) = value else {
        return AspectRatio::default();
    };
    let mut tokens = value.split_whitespace().peekable();
    // `defer` only applies to `<image>` elements referencing SVGs.
    if tokens.peek() == Some(&"defer") {
        tokens.next();
    }
    let Some(align) = tokens.next() else {
        return AspectRatio::default();
    };
    let slice = match tokens.next() {
        None | Some("meet") => false,
        Some("slice") => true,
        Some(_) => return AspectRatio::default(),
    };
    if tokens.next().is_some() {
        return AspectRatio::default();
    }
    if align == "none" {
        return AspectRatio { align: None, slice };
    }
    let axis = |value: &str| match value {
        "Min" => Some(0.0),
        "Mid" => Some(0.5),
        "Max" => Some(1.0),
        _ => None,
    };
    let position = align
        .strip_prefix('x')
        .and_then(|rest| rest.get(..3).zip(rest.get(3..)))
        .and_then(|(x, rest)| Some((axis(x)?, axis(rest.strip_prefix('Y')?)?)));
    match position {
        Some(align) => AspectRatio {
            align: Some(align),
            slice,
        },
        None => AspectRatio::default(),
    }
}

/// A `viewBox`: `x y width height` with a positive size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ViewBox {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) width: f64,
    pub(super) height: f64,
}

pub(super) fn parse_view_box(value: Option<&str>) -> Option<ViewBox> {
    let numbers = super::number::parse_numbers(value?);
    let [x, y, width, height] = numbers.as_slice() else {
        return None;
    };
    (*width > 0.0 && *height > 0.0).then_some(ViewBox {
        x: *x,
        y: *y,
        width: *width,
        height: *height,
    })
}

/// The transform that fits `view_box` into a viewport of `width` ×
/// `height` at the origin.
pub(super) fn view_box_transform(
    view_box: ViewBox,
    aspect: AspectRatio,
    width: f64,
    height: f64,
) -> Matrix {
    let sx = width / view_box.width;
    let sy = height / view_box.height;
    let Some((align_x, align_y)) = aspect.align else {
        return Matrix::scale(sx, sy).then(Matrix::translate(-view_box.x, -view_box.y));
    };
    let scale = if aspect.slice { sx.max(sy) } else { sx.min(sy) };
    let x = (width - view_box.width * scale) * align_x;
    let y = (height - view_box.height * scale) * align_y;
    Matrix::translate(x, y)
        .then(Matrix::scale(scale, scale))
        .then(Matrix::translate(-view_box.x, -view_box.y))
}
