//! Floating-point helpers of the JPEG 2000 decoder, adapted from `hayro-jpeg2000`'s `math`
//! module.
//!
//! Upstream runs the inverse wavelet transform, the multi-component transform and the colour
//! conversions on eight-lane SIMD vectors and has a scalar fallback for builds without SIMD.
//! RentnerPDF keeps only that scalar fallback: [`F32x8`] holds eight lanes and evaluates every
//! operation lane by lane, in the same order and with the same rounding as upstream's scalar
//! path. The callers keep upstream's split into eight-sample chunks and a scalar remainder,
//! because the two parts use slightly different formulas in some lifting steps.

use std::ops::{Add, Deref, DerefMut, Mul, Sub};

/// The number of lanes of [`F32x8`] and the padding granularity of [`PaddedBuffer`].
pub(crate) const LANES: usize = 8;

/// Eight `f32` lanes, evaluated one after another.
#[derive(Copy, Clone)]
pub(crate) struct F32x8([f32; LANES]);

impl F32x8 {
    /// Read the first eight values of `slice`.
    #[inline(always)]
    pub(crate) fn from_slice(slice: &[f32]) -> Self {
        let mut lanes = [0.0_f32; LANES];
        lanes.copy_from_slice(&slice[..LANES]);
        Self(lanes)
    }

    /// Repeat `value` in all lanes.
    #[inline(always)]
    pub(crate) fn splat(value: f32) -> Self {
        Self([value; LANES])
    }

    /// Compute `self * mul + addend` in every lane with [`mul_add`].
    #[inline(always)]
    pub(crate) fn mul_add(self, mul: Self, addend: Self) -> Self {
        Self(std::array::from_fn(|i| {
            mul_add(self.0[i], mul.0[i], addend.0[i])
        }))
    }

    /// Round every lane down.
    #[inline(always)]
    pub(crate) fn floor(self) -> Self {
        Self(std::array::from_fn(|i| self.0[i].floor()))
    }

    /// Write the lanes to the first eight values of `slice`.
    #[inline(always)]
    pub(crate) fn store(self, slice: &mut [f32]) {
        slice[..LANES].copy_from_slice(&self.0);
    }

    /// Interleave the lower halves of `self` and `other`.
    #[inline(always)]
    pub(crate) fn zip_low(self, other: Self) -> Self {
        let (a, b) = (self.0, other.0);
        Self([a[0], b[0], a[1], b[1], a[2], b[2], a[3], b[3]])
    }

    /// Interleave the upper halves of `self` and `other`.
    #[inline(always)]
    pub(crate) fn zip_high(self, other: Self) -> Self {
        let (a, b) = (self.0, other.0);
        Self([a[4], b[4], a[5], b[5], a[6], b[6], a[7], b[7]])
    }

    /// The lane-wise minimum.
    #[inline(always)]
    pub(crate) fn min(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i].min(other.0[i])))
    }

    /// The lane-wise maximum.
    #[inline(always)]
    pub(crate) fn max(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i].max(other.0[i])))
    }
}

impl Add for F32x8 {
    type Output = Self;

    #[inline(always)]
    fn add(self, rhs: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + rhs.0[i]))
    }
}

impl Add<f32> for F32x8 {
    type Output = Self;

    #[inline(always)]
    fn add(self, rhs: f32) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + rhs))
    }
}

impl Sub for F32x8 {
    type Output = Self;

    #[inline(always)]
    fn sub(self, rhs: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] - rhs.0[i]))
    }
}

impl Mul for F32x8 {
    type Output = Self;

    #[inline(always)]
    fn mul(self, rhs: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] * rhs.0[i]))
    }
}

impl Mul<f32> for F32x8 {
    type Output = Self;

    #[inline(always)]
    fn mul(self, rhs: f32) -> Self {
        Self(std::array::from_fn(|i| self.0[i] * rhs))
    }
}

/// Compute `a * b + c`.
///
/// Like upstream's scalar path, this fuses the operation only where the target has a fused
/// multiply-add instruction at compile time, and rounds twice everywhere else.
#[inline(always)]
pub(crate) fn mul_add(a: f32, b: f32, c: f32) -> f32 {
    #[cfg(any(
        all(
            any(target_arch = "x86", target_arch = "x86_64"),
            target_feature = "fma"
        ),
        all(target_arch = "aarch64", target_feature = "neon")
    ))]
    {
        f32::mul_add(a, b, c)
    }
    #[cfg(not(any(
        all(
            any(target_arch = "x86", target_arch = "x86_64"),
            target_feature = "fma"
        ),
        all(target_arch = "aarch64", target_feature = "neon")
    )))]
    {
        a * b + c
    }
}

/// Round to the nearest 8-bit value; the cast saturates out-of-range values.
#[inline(always)]
pub(crate) fn round_to_u8(x: f32) -> u8 {
    (x + 0.5) as u8
}

/// Two to the power of `exp`, also for negative exponents.
///
/// Built from the exponent bits, which gives upstream's values (`1 << exp` as a float, or its
/// reciprocal) without their overflow from an exponent of 32 on.
#[inline(always)]
pub(crate) fn pow2i(exp: i32) -> f32 {
    match exp {
        -126..=127 => f32::from_bits(((exp + 127) as u32) << 23),
        128.. => f32::INFINITY,
        _ => 0.0,
    }
}

/// Decoded samples, zero-padded to a multiple of [`LANES`] so that chunked processing covers
/// every sample. Upstream calls it `SimdBuffer`.
#[derive(Debug, Clone)]
pub(crate) struct PaddedBuffer {
    data: Vec<f32>,
    original_len: usize,
}

impl PaddedBuffer {
    /// A buffer of `original_len` zeros plus the padding, or `None` if its length overflows.
    pub(crate) fn zeros(original_len: usize) -> Option<Self> {
        let padded_len = Self::padded_len(original_len)?;
        let data = vec![0.0; padded_len];
        Some(Self { data, original_len })
    }

    /// The samples without the padding.
    pub(crate) fn truncated(&self) -> &[f32] {
        &self.data[..self.original_len]
    }

    // Always adds padding, a full chunk if `original_len` is already a multiple of the lanes.
    pub(crate) fn padded_len(original_len: usize) -> Option<usize> {
        let remainder = original_len % LANES;
        let padding = LANES - remainder;
        original_len.checked_add(padding)
    }
}

impl Deref for PaddedBuffer {
    type Target = [f32];

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

impl DerefMut for PaddedBuffer {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powers_of_two_match_upstreams_shifts_and_do_not_overflow() {
        for exp in 0..32 {
            assert_eq!(pow2i(exp).to_bits(), ((1_u32 << exp) as f32).to_bits());
            assert_eq!(
                pow2i(-exp).to_bits(),
                (1.0 / (1_u32 << exp) as f32).to_bits()
            );
        }
        assert_eq!(pow2i(32), 4_294_967_296.0);
        assert_eq!(pow2i(33), 8_589_934_592.0);
        assert_eq!(pow2i(i32::MAX), f32::INFINITY);
        assert_eq!(pow2i(i32::MIN), 0.0);
    }

    #[test]
    fn padded_lengths_do_not_overflow() {
        assert_eq!(PaddedBuffer::padded_len(0), Some(LANES));
        assert_eq!(PaddedBuffer::padded_len(9), Some(16));
        assert_eq!(PaddedBuffer::padded_len(usize::MAX), None);
    }
}
