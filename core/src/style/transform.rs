//! The transform of a box, as Tailwind builds it from `translate-*`,
//! `rotate-*`, `scale-*`, `skew-*` and `origin-*`.

use super::units::Length;
use crate::display::Affine as Matrix;
use crate::geometry::{Affine, Vec2};
use crate::math::{sin_cos_degrees, tan_degrees};

const CENTER: Length = Length::percent(50.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Axis {
    X,
    Y,
}

/// What one transform utility sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum TransformDecl {
    Origin([Length; 2]),
    Translate(Axis, Length),
    TranslateNone,
    /// Degrees, clockwise.
    Rotate(f32),
    RotateNone,
    Scale(Axis, f32),
    ScaleNone,
    /// Degrees.
    Skew(Axis, f32),
    /// `transform-none`: of these utilities, only `skew-*` uses `transform`.
    SkewNone,
}

/// The specified transform of one node; a property without a value is `none`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TransformStyle {
    origin: [Length; 2],
    translate: Option<[Length; 2]>,
    rotate: Option<f32>,
    scale: Option<[f32; 2]>,
    skew: Option<[f32; 2]>,
}

impl Default for TransformStyle {
    fn default() -> Self {
        Self {
            origin: [CENTER; 2],
            translate: None,
            rotate: None,
            scale: None,
            skew: None,
        }
    }
}

/// Sets one axis; the other one keeps its value.
fn set<T: Copy>(property: &mut Option<[T; 2]>, initial: T, axis: Axis, value: T) {
    let [x, y] = property.get_or_insert([initial; 2]);
    match axis {
        Axis::X => *x = value,
        Axis::Y => *y = value,
    }
}

impl TransformStyle {
    pub(super) fn apply(&mut self, decl: TransformDecl) {
        match decl {
            TransformDecl::Origin(value) => self.origin = value,
            TransformDecl::Translate(axis, value) => {
                set(&mut self.translate, Length::ZERO, axis, value);
            }
            TransformDecl::TranslateNone => self.translate = None,
            TransformDecl::Rotate(degrees) => self.rotate = Some(degrees),
            TransformDecl::RotateNone => self.rotate = None,
            TransformDecl::Scale(axis, value) => set(&mut self.scale, 1.0, axis, value),
            TransformDecl::ScaleNone => self.scale = None,
            TransformDecl::Skew(axis, value) => set(&mut self.skew, 0.0, axis, value),
            TransformDecl::SkewNone => self.skew = None,
        }
    }

    /// The transform for a font size in points; `None` when every property
    /// is `none`.
    pub(crate) fn resolve(&self, font_size: f32) -> Option<Transform> {
        if self.translate.is_none()
            && self.rotate.is_none()
            && self.scale.is_none()
            && self.skew.is_none()
        {
            return None;
        }
        let [scale_x, scale_y] = self.scale.unwrap_or([1.0; 2]).map(f64::from);
        let (sin, cos) = sin_cos_degrees(f64::from(self.rotate.unwrap_or(0.0)));
        // A right angle has no tangent: the box has no area left.
        let [tan_x, tan_y] = self
            .skew
            .unwrap_or([0.0; 2])
            .map(|degrees| tan_degrees(f64::from(degrees)).unwrap_or(f64::INFINITY));
        let rotate = Affine::new([cos, sin, -sin, cos, 0.0, 0.0]);
        let scale = Affine::scale_non_uniform(scale_x, scale_y);
        // `transform: skewX() skewY()`.
        let skew = Affine::new([1.0 + tan_x * tan_y, tan_y, tan_x, 1.0, 0.0, 0.0]);
        Some(Transform {
            translate: self.translate.unwrap_or([Length::ZERO; 2]),
            linear: rotate * scale * skew,
            origin: self.origin,
            font_size,
        })
    }
}

/// The transform of a box of any size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Transform {
    /// Percentages refer to the border box, as in `origin`.
    translate: [Length; 2],
    /// Rotation, scale and skew.
    linear: Affine,
    origin: [Length; 2],
    font_size: f32,
}

impl Transform {
    /// The matrix for a border box `[x, y, width, height]` in page
    /// coordinates; `None` if nothing of the box remains visible.
    pub(crate) fn matrix(&self, [x, y, width, height]: [f32; 4]) -> Option<Matrix> {
        let resolve = |[across, down]: [Length; 2]| {
            Vec2::new(
                f64::from(across.resolve(width, self.font_size)),
                f64::from(down.resolve(height, self.font_size)),
            )
        };
        let origin = Vec2::new(f64::from(x), f64::from(y)) + resolve(self.origin);
        let matrix = Affine::translate(origin + resolve(self.translate))
            * self.linear
            * Affine::translate(-origin);
        // Adding zero turns a negative zero into a positive one.
        let values = matrix.as_coeffs().map(|value| value as f32 + 0.0);
        let [a, b, c, d, ..] = values;
        ((a * d - b * c).is_normal() && values.iter().all(|value| value.is_finite()))
            .then_some(Matrix(values))
    }
}
