//! Font matrices and the transform from charstring coordinates to the pen,
//! as read-fonts applies them after FreeType.

use super::cursor::Cursor;
use super::fixed::{Fixed, Matrix};
use super::num::{self, POWER_TENS};

/// Concatenates two matrices with a scaling, as FreeType concatenates the
/// matrices of the Top DICT and a Font DICT: the translation of `b` is
/// transformed by the upper 2x2 of `a`.
pub(crate) fn combine_scaled(a: &Matrix, b: &Matrix, scale: i32) -> Matrix {
    let a = a.elements;
    let b = b.elements;
    let value = Fixed::from_i32(scale);
    let xx = a[0].mul_div(b[0], value) + a[2].mul_div(b[1], value);
    let yx = a[1].mul_div(b[0], value) + a[3].mul_div(b[1], value);
    let xy = a[0].mul_div(b[2], value) + a[2].mul_div(b[3], value);
    let yy = a[1].mul_div(b[2], value) + a[3].mul_div(b[3], value);
    let (x, y) = (b[4], b[5]);
    let dx = x.mul_div(a[0], value) + y.mul_div(a[2], value);
    let dy = x.mul_div(a[1], value) + y.mul_div(a[3], value);
    Matrix {
        elements: [xx, yx, xy, yy, dx, dy],
    }
}

/// Whether a matrix is degenerate, as FreeType's `FT_Matrix_Check` decides.
pub(crate) fn is_degenerate(matrix: &Matrix) -> bool {
    let [mut xx, mut yx, mut xy, mut yy, ..] = matrix.elements.map(|x| i64::from(x.to_bits()));
    let value = xx.abs() | yx.abs() | xy.abs() | yy.abs();
    if value == 0 || value > 0x7FFF_FFFF {
        return true;
    }
    // Scale the matrix to avoid overflow.
    let msb = 63 - value.leading_zeros() as i32;
    let shift = msb - 12;
    if shift > 0 {
        xx >>= shift;
        xy >>= shift;
        yx >>= shift;
        yy >>= shift;
    }
    let temp1 = 32 * (xx * yy - xy * yx).abs();
    let temp2 = xx * xx + xy * xy + yx * yx + yy * yy;
    temp1 <= temp2
}

/// A matrix with the units per em it implies.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) struct ScaledFontMatrix {
    pub(crate) matrix: Matrix,
    pub(crate) scale: i32,
}

impl ScaledFontMatrix {
    /// Reads the six numbers of a FontMatrix with dynamic scaling; `None`
    /// for unreadable numbers, scalings out of range or a degenerate matrix.
    pub(crate) fn parse(cursor: &mut Cursor<'_>) -> Option<Self> {
        let mut values = [Fixed::ZERO; 6];
        let mut scalings = [0i32; 6];
        let mut max_scaling = i32::MIN;
        let mut min_scaling = i32::MAX;
        for (value, scaling) in values.iter_mut().zip(&mut scalings) {
            let (v, s) = num::parse_fixed_dynamic(cursor).ok()?;
            if v != Fixed::ZERO {
                max_scaling = max_scaling.max(s);
                min_scaling = min_scaling.min(s);
            }
            *value = v;
            *scaling = s;
        }
        if !(-9..=0).contains(&max_scaling)
            || max_scaling.wrapping_sub(min_scaling) < 0
            || max_scaling.wrapping_sub(min_scaling) > 9
        {
            return None;
        }
        for (value, scaling) in values.iter_mut().zip(scalings) {
            if *value == Fixed::ZERO {
                continue;
            }
            let divisor = usize::try_from(max_scaling - scaling)
                .ok()
                .and_then(|index| POWER_TENS.get(index))
                .copied()
                .unwrap_or(1);
            let half_divisor = divisor >> 1;
            let bits = value.to_bits();
            *value = Fixed::from_bits(if *value < Fixed::ZERO {
                if i32::MIN + half_divisor < bits {
                    (bits - half_divisor) / divisor
                } else {
                    i32::MIN / divisor
                }
            } else if i32::MAX - half_divisor > bits {
                (bits + half_divisor) / divisor
            } else {
                i32::MAX / divisor
            });
        }
        let matrix = Matrix { elements: values };
        if is_degenerate(&matrix) {
            return None;
        }
        let scale = POWER_TENS
            .get(max_scaling.unsigned_abs() as usize)
            .copied()
            .unwrap_or(1);
        Some(Self { matrix, scale })
    }

    /// The matrix scaled so that its y scale is 1, with the units per em
    /// adjusted to match.
    #[must_use]
    pub(crate) fn normalize(&self) -> Self {
        let mut matrix = self.matrix.elements;
        let mut scale = self.scale;
        let factor = if matrix[3] != Fixed::ZERO {
            matrix[3].abs()
        } else {
            // yx if yy is zero.
            matrix[1].abs()
        };
        if factor != Fixed::ONE {
            scale = (Fixed::from_bits(scale) / factor).to_bits();
            for value in &mut matrix {
                *value /= factor;
            }
        }
        // FreeType drops the fractional parts of the translation.
        for offset in &mut matrix[4..] {
            *offset = Fixed::from_bits(offset.to_bits() >> 16);
        }
        Self {
            matrix: Matrix { elements: matrix },
            scale,
        }
    }
}

/// A font matrix and an optional scale from font units to 26.6.
#[derive(Copy, Clone, PartialEq, Eq, Default, Debug)]
pub(crate) struct Transform {
    pub(crate) matrix: Matrix,
    pub(crate) scale: Option<Fixed>,
}

impl Transform {
    /// The scale for `ppem` pixels per em and `upem` units per em.
    pub(crate) fn compute_scale(ppem: f32, upem: i32) -> Fixed {
        Fixed::from_bits((ppem * 64.0) as i32) / Fixed::from_bits(upem.max(1))
    }

    /// Applies the transform to a horizontal metric such as an advance width.
    pub(crate) fn transform_h_metric(&self, metric: Fixed) -> Fixed {
        let mut metric = Fixed::from_bits(metric.to_i32());
        let [xx, _, _, _, dx, _] = self.matrix.elements;
        if xx != Fixed::ONE {
            metric *= xx;
        }
        metric += dx;
        match self.scale {
            // The product is 26.6; the result stays 16.16.
            Some(scale) => Fixed::from_bits((metric * scale).to_bits() << 10),
            // Font units, back to 16.16.
            None => Fixed::from_bits(metric.to_bits() << 16),
        }
    }
}
