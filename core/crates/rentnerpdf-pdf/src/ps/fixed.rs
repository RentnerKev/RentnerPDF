//! 16.16 fixed-point numbers with the rounding of font-types' `Fixed`, which
//! follows FreeType.
//!
//! Arithmetic wraps where font-types wraps in release builds, so overflowing
//! values of malformed fonts give the same results without panicking.

use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub};

/// A 32-bit signed fixed-point number with 16 fractional bits.
#[derive(Copy, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) struct Fixed(i32);

impl Fixed {
    pub(crate) const ZERO: Self = Self(0);
    pub(crate) const ONE: Self = Self(1 << 16);
    const INT_MASK: i32 = !0 << 16;

    pub(crate) const fn from_bits(bits: i32) -> Self {
        Self(bits)
    }

    pub(crate) const fn to_bits(self) -> i32 {
        self.0
    }

    /// The integer `value`; the bits shifted out of an i32 are lost.
    pub(crate) const fn from_i32(value: i32) -> Self {
        Self(value << 16)
    }

    /// The value rounded to an integer.
    pub(crate) const fn to_i32(self) -> i32 {
        self.0.wrapping_add(0x8000) >> 16
    }

    pub(crate) fn to_f32(self) -> f32 {
        const SCALE: f32 = 1.0 / 65536.0;
        self.0 as f32 * SCALE
    }

    pub(crate) const fn abs(self) -> Self {
        Self(self.0.wrapping_abs())
    }

    pub(crate) const fn floor(self) -> Self {
        Self(self.0 & Self::INT_MASK)
    }

    /// `self * a / b` with a 64-bit intermediate, rounded; 0x7FFFFFFF if `b`
    /// is zero.
    pub(crate) fn mul_div(self, a: Self, b: Self) -> Self {
        let mut sign = 1;
        let mut su = self.0 as u64;
        let mut au = a.0 as u64;
        let mut bu = b.0 as u64;
        if self.0 < 0 {
            su = 0u64.wrapping_sub(su);
            sign = -1;
        }
        if a.0 < 0 {
            au = 0u64.wrapping_sub(au);
            sign = -sign;
        }
        if b.0 < 0 {
            bu = 0u64.wrapping_sub(bu);
            sign = -sign;
        }
        let result = su
            .wrapping_mul(au)
            .wrapping_add(bu >> 1)
            .checked_div(bu)
            .unwrap_or(0x7FFF_FFFF);
        Self(if sign < 0 {
            (result as i32).wrapping_neg()
        } else {
            result as i32
        })
    }
}

impl Add for Fixed {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0.wrapping_add(other.0))
    }
}

impl AddAssign for Fixed {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for Fixed {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0.wrapping_sub(other.0))
    }
}

impl Neg for Fixed {
    type Output = Self;

    fn neg(self) -> Self {
        Self(self.0.wrapping_neg())
    }
}

impl Mul for Fixed {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        let product = i64::from(self.0) * i64::from(other.0);
        Self(((product + 0x8000 - i64::from(product < 0)) >> 16) as i32)
    }
}

impl MulAssign for Fixed {
    fn mul_assign(&mut self, other: Self) {
        *self = *self * other;
    }
}

impl Div for Fixed {
    type Output = Self;

    fn div(self, other: Self) -> Self {
        let negative = (self.0 < 0) ^ (other.0 < 0);
        let a = u64::from(self.0.unsigned_abs());
        let b = u64::from(other.0.unsigned_abs());
        let quotient = ((a << 16) + (b >> 1))
            .checked_div(b)
            .map_or(0x7FFF_FFFF, |quotient| quotient as u32);
        Self(if negative {
            (quotient as i32).wrapping_neg()
        } else {
            quotient as i32
        })
    }
}

impl DivAssign for Fixed {
    fn div_assign(&mut self, other: Self) {
        *self = *self / other;
    }
}

/// An affine transform of fixed-point numbers, `[xx, yx, xy, yy, dx, dy]`.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) struct Matrix {
    pub(crate) elements: [Fixed; 6],
}

impl Matrix {
    pub(crate) const IDENTITY: Self = Self {
        elements: [
            Fixed::ONE,
            Fixed::ZERO,
            Fixed::ZERO,
            Fixed::ONE,
            Fixed::ZERO,
            Fixed::ZERO,
        ],
    };

    pub(crate) fn transform(&self, x: Fixed, y: Fixed) -> (Fixed, Fixed) {
        let [xx, yx, xy, yy, dx, dy] = self.elements;
        (xx * x + xy * y + dx, yx * x + yy * y + dy)
    }
}

impl Default for Matrix {
    fn default() -> Self {
        Self::IDENTITY
    }
}
