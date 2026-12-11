//! Fixed-point numbers with the arithmetic of fontations' `font-types`.
//!
//! Variation coordinates, deltas and outline points are computed in these
//! types with the rounding of `font-types` (which follows FreeType), so that
//! outlines and metrics come out bit for bit as `skrifa` computes them.
//! Additions, subtractions and negations wrap where `font-types` would
//! overflow (it panics there in debug builds).

use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// A signed 16.16 fixed-point number.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fixed(i32);

impl Fixed {
    /// 0.
    pub const ZERO: Self = Self(0);
    /// 1.
    pub const ONE: Self = Self(0x10000);
    /// -1.
    pub const NEG_ONE: Self = Self(-0x10000);
    /// The bits of the integer part.
    const INT_MASK: i32 = !0 << 16;

    /// The number with these bits.
    pub const fn from_bits(bits: i32) -> Self {
        Self(bits)
    }

    /// The bits of the number.
    pub const fn to_bits(self) -> i32 {
        self.0
    }

    /// The integer `value`; the bits wrap if it is outside the range.
    pub const fn from_i32(value: i32) -> Self {
        Self(value << 16)
    }

    /// The nearest integer, halves rounded up.
    pub const fn to_i32(self) -> i32 {
        self.0.wrapping_add(0x8000) >> 16
    }

    /// The nearest 2.14 number, halves rounded up.
    pub const fn to_f2dot14(self) -> F2Dot14 {
        F2Dot14((self.0.wrapping_add(2) >> 2) as i16)
    }

    /// The nearest 26.6 number, halves rounded up.
    pub(crate) const fn to_f26dot6(self) -> F26Dot6 {
        F26Dot6::from_bits(self.0.wrapping_add(0x200) >> 10)
    }

    /// The value in single precision.
    pub fn to_f32(self) -> f32 {
        const SCALE: f32 = 1.0 / 65536.0;
        self.0 as f32 * SCALE
    }

    /// The value in double precision; exact.
    pub fn to_f64(self) -> f64 {
        let int = ((self.0 & Self::INT_MASK) >> 16) as f64;
        let fract = (self.0 & !Self::INT_MASK) as f64 / 65536.0;
        int + fract
    }

    /// The nearest number to `value`, halves rounded away from 0; saturates
    /// outside the range and is 0 for NaN.
    pub fn from_f64(value: f64) -> Self {
        let fract = f64::from(u8::from(value.is_sign_positive())) - 0.5;
        Self((value * 65536.0 + fract) as i32)
    }

    /// `self * a / b` with a 64-bit intermediate product, rounded as
    /// FreeType's `FT_MulDiv`; `b == 0` gives the largest number with the
    /// sign of the product.
    pub const fn mul_div(self, a: Self, b: Self) -> Self {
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
        let result = match su.wrapping_mul(au).wrapping_add(bu >> 1).checked_div(bu) {
            Some(result) => result,
            None => 0x7FFF_FFFF,
        };
        Self(if sign < 0 {
            (result as i32).wrapping_neg()
        } else {
            result as i32
        })
    }

    pub(crate) const fn saturating_sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0))
    }

    /// The absolute value; wraps for the smallest number.
    pub(crate) const fn abs(self) -> Self {
        Self(self.0.wrapping_abs())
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

impl SubAssign for Fixed {
    fn sub_assign(&mut self, other: Self) {
        *self = *self - other;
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

    /// The product, rounded to nearest with halves away from 0.
    fn mul(self, other: Self) -> Self {
        let ab = i64::from(self.0) * i64::from(other.0);
        Self(((ab + 0x8000 - i64::from(ab < 0)) >> 16) as i32)
    }
}

impl Div for Fixed {
    type Output = Self;

    /// The quotient, rounded to nearest; division by 0 gives the largest
    /// number with the sign of the dividend.
    fn div(self, other: Self) -> Self {
        let sign = (self.0 < 0) ^ (other.0 < 0);
        let au = u64::from(self.0.unsigned_abs());
        let bu = u64::from(other.0.unsigned_abs());
        let q = ((au << 16) + (bu >> 1))
            .checked_div(bu)
            .map_or(0x7FFF_FFFF_u32, |q| q as u32);
        Self(if sign {
            (q as i32).wrapping_neg()
        } else {
            q as i32
        })
    }
}

/// A signed 2.14 fixed-point number: a normalized variation coordinate.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct F2Dot14(i16);

impl F2Dot14 {
    /// 0.
    pub const ZERO: Self = Self(0);
    /// The bits of the integer part.
    const INT_MASK: i16 = !0 << 14;

    /// The number with these bits.
    pub const fn from_bits(bits: i16) -> Self {
        Self(bits)
    }

    /// The bits of the number.
    pub const fn to_bits(self) -> i16 {
        self.0
    }

    /// The same number in 16.16.
    pub const fn to_fixed(self) -> Fixed {
        Fixed(self.0 as i32 * 4)
    }

    /// The value in single precision; exact.
    pub fn to_f32(self) -> f32 {
        let int = ((self.0 & Self::INT_MASK) >> 14) as f32;
        let fract = (self.0 & !Self::INT_MASK) as f32 / 16384.0;
        int + fract
    }
}

/// A signed 26.6 fixed-point number: a coordinate of an outline point.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct F26Dot6(i32);

impl F26Dot6 {
    pub(crate) const ZERO: Self = Self(0);

    pub(crate) const fn from_bits(bits: i32) -> Self {
        Self(bits)
    }

    pub(crate) const fn to_bits(self) -> i32 {
        self.0
    }

    /// The integer `value`; the bits wrap if it is outside the range.
    pub(crate) const fn from_i32(value: i32) -> Self {
        Self(value << 6)
    }

    /// The nearest integer, halves rounded up.
    pub(crate) const fn to_i32(self) -> i32 {
        self.0.wrapping_add(32) >> 6
    }

    pub(crate) fn to_f32(self) -> f32 {
        const SCALE: f32 = 1.0 / 64.0;
        self.0 as f32 * SCALE
    }

    /// The midpoint as FreeType computes it: the wrapping sum halved,
    /// rounded toward 0.
    pub(crate) const fn midpoint(self, other: Self) -> Self {
        Self(self.0.wrapping_add(other.0) / 2)
    }
}

impl Add for F26Dot6 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0.wrapping_add(other.0))
    }
}

impl AddAssign for F26Dot6 {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl Sub for F26Dot6 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0.wrapping_sub(other.0))
    }
}

/// A point of an outline.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Point<T> {
    pub(crate) x: T,
    pub(crate) y: T,
}

impl<T> Point<T> {
    pub(crate) const fn new(x: T, y: T) -> Self {
        Self { x, y }
    }

    pub(crate) fn map<U>(self, f: impl Fn(T) -> U) -> Point<U> {
        Point::new(f(self.x), f(self.y))
    }
}

impl<T: Add<Output = T>> Add for Point<T> {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl<T: Add<Output = T> + Copy> AddAssign for Point<T> {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl<T: Sub<Output = T>> Sub for Point<T> {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}
