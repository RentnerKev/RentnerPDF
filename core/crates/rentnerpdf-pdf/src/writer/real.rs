//! Shortest round-trip decimal formatting of `f32` PDF reals.
//!
//! The digit search is the `f32` path of [Ryū](https://github.com/ulfjack/ryu)
//! (Apache-2.0 OR BSL-1.0, Copyright 2018 Ulf Adams), adapted from the `ryu`
//! crate 1.0.23 by David Tolnay and used under the Boost Software License 1.0
//! (see `THIRD_PARTY_NOTICES.md`). Its power-of-five tables are computed at
//! compile time here instead of being stored as literals.

#[cfg(test)]
mod tests;

use super::integer::IntegerBuffer;

const MANTISSA_BITS: u32 = 23;
const EXPONENT_BITS: u32 = 8;
const BIAS: i32 = 127;

/// The bit widths the power-of-five factors are normalised to. They are the
/// upper 64 bits of `ryu`'s 125-bit `f64` factors, which its `f32` path uses.
const POW5_BITCOUNT: i32 = 61;
const POW5_INV_BITCOUNT: i32 = 61;

/// The longest decimal notation [`RealBuffer::format_finite`] writes: a sign,
/// `0.`, five zeros and nine digits.
const CAPACITY: usize = 17;

/// Integral values up to this many digits keep a `.0`, like Ryū. Beyond it,
/// and below 10⁻⁶, Ryū switches to exponent notation.
const MAX_INTEGRAL_DIGITS: i32 = 13;
const MAX_LEADING_ZEROS: i32 = 5;

/// `5^i` scaled to `POW5_BITCOUNT` bits and truncated, for the smallest
/// binary exponent `e2 = -151` (`i <= 46`) and the one extra digit (`i + 1`).
const POW5: [u64; 48] = {
    let mut table = [0; 48];
    let mut power: u128 = 1;
    let mut i = 0;
    while i < table.len() {
        let bits = pow5bits(i as i32);
        table[i] = if bits <= POW5_BITCOUNT {
            (power << (POW5_BITCOUNT - bits)) as u64
        } else {
            (power >> (bits - POW5_BITCOUNT)) as u64
        };
        power *= 5;
        i += 1;
    }
    table
};

/// `floor(2^(pow5bits(q) - 1 + POW5_INV_BITCOUNT) / 5^q) + 1`, for the largest
/// binary exponent `e2 = 102` (`q <= 30`).
const POW5_INV: [u64; 31] = {
    let mut table = [0; 31];
    let mut power: u128 = 1;
    let mut q = 0;
    while q < table.len() {
        let shift = pow5bits(q as i32) - 1 + POW5_INV_BITCOUNT;
        table[q] = floor_pow2_div(shift as u32, power) as u64 + 1;
        power *= 5;
        q += 1;
    }
    table
};

/// `floor(2^n / divisor)` by long division, since `2^n` can exceed `u128`.
/// The quotient must fit in 64 bits.
const fn floor_pow2_div(n: u32, divisor: u128) -> u128 {
    let mut quotient = 0;
    let mut remainder = 0;
    let mut position = 0;
    while position <= n {
        // 2^n is a one followed by n zeros.
        remainder = (remainder << 1) | (position == 0) as u128;
        quotient <<= 1;
        if remainder >= divisor {
            remainder -= divisor;
            quotient |= 1;
        }
        position += 1;
    }
    quotient
}

/// `1` for `e == 0`, otherwise `ceil(log2(5^e))`; exact for `0 <= e <= 3528`.
const fn pow5bits(e: i32) -> i32 {
    (((e as u32) * 1_217_359) >> 19) as i32 + 1
}

/// `floor(log10(2^e))` for `0 <= e <= 1650`.
fn log10_pow2(e: i32) -> u32 {
    ((e as u32) * 78_913) >> 18
}

/// `floor(log10(5^e))` for `0 <= e <= 2620`.
fn log10_pow5(e: i32) -> u32 {
    ((e as u32) * 732_923) >> 20
}

fn pow5_factor(mut value: u32) -> u32 {
    let mut count = 0;
    while value.is_multiple_of(5) {
        value /= 5;
        count += 1;
    }
    count
}

fn multiple_of_power_of_5(value: u32, p: u32) -> bool {
    pow5_factor(value) >= p
}

fn multiple_of_power_of_2(value: u32, p: u32) -> bool {
    value & ((1 << p) - 1) == 0
}

/// `floor(m * factor / 2^shift)` for `shift > 32`, in two 64-bit products so
/// 32-bit targets such as WebAssembly avoid a 128-bit multiplication.
#[inline]
fn mul_shift(m: u32, factor: u64, shift: i32) -> u32 {
    let low = u64::from(m) * (factor & 0xffff_ffff);
    let high = u64::from(m) * (factor >> 32);
    (((low >> 32) + high) >> (shift - 32)) as u32
}

#[inline]
fn mul_pow5_inv_div_pow2(m: u32, q: u32, j: i32) -> u32 {
    mul_shift(m, POW5_INV[q as usize], j)
}

#[inline]
fn mul_pow5_div_pow2(m: u32, i: u32, j: i32) -> u32 {
    mul_shift(m, POW5[i as usize], j)
}

/// The shortest decimal `digits * 10^exponent` that reads back as the finite,
/// non-zero `f32` with these IEEE fields; of several, the closest, with ties
/// to even.
fn shortest(ieee_mantissa: u32, ieee_exponent: u32) -> (u32, i32) {
    // Two extra bits for the bounds of the rounding interval.
    let (e2, m2) = if ieee_exponent == 0 {
        (1 - BIAS - MANTISSA_BITS as i32 - 2, ieee_mantissa)
    } else {
        (
            ieee_exponent as i32 - BIAS - MANTISSA_BITS as i32 - 2,
            (1 << MANTISSA_BITS) | ieee_mantissa,
        )
    };
    let accept_bounds = m2 & 1 == 0;

    // The interval of decimals that round to the value.
    let mv = 4 * m2;
    let mp = 4 * m2 + 2;
    // The lower bound is closer at powers of two.
    let mm_shift = u32::from(ieee_mantissa != 0 || ieee_exponent <= 1);
    let mm = 4 * m2 - 1 - mm_shift;

    let mut vr: u32;
    let mut vp: u32;
    let mut vm: u32;
    let e10: i32;
    let mut vm_is_trailing_zeros = false;
    let mut vr_is_trailing_zeros = false;
    let mut last_removed_digit = 0_u32;
    if e2 >= 0 {
        let q = log10_pow2(e2);
        e10 = q as i32;
        let k = POW5_INV_BITCOUNT + pow5bits(q as i32) - 1;
        let i = -e2 + q as i32 + k;
        vr = mul_pow5_inv_div_pow2(mv, q, i);
        vp = mul_pow5_inv_div_pow2(mp, q, i);
        vm = mul_pow5_inv_div_pow2(mm, q, i);
        if q != 0 && (vp - 1) / 10 <= vm / 10 {
            // One removed digit is needed even when the loop below does not run.
            let l = POW5_INV_BITCOUNT + pow5bits(q as i32 - 1) - 1;
            last_removed_digit = mul_pow5_inv_div_pow2(mv, q - 1, -e2 + q as i32 - 1 + l) % 10;
        }
        if q <= 9 {
            // At most one of mp, mv and mm is a multiple of 5.
            if mv.is_multiple_of(5) {
                vr_is_trailing_zeros = multiple_of_power_of_5(mv, q);
            } else if accept_bounds {
                vm_is_trailing_zeros = multiple_of_power_of_5(mm, q);
            } else {
                vp -= u32::from(multiple_of_power_of_5(mp, q));
            }
        }
    } else {
        let q = log10_pow5(-e2);
        e10 = q as i32 + e2;
        let i = -e2 - q as i32;
        let k = pow5bits(i) - POW5_BITCOUNT;
        let mut j = q as i32 - k;
        vr = mul_pow5_div_pow2(mv, i as u32, j);
        vp = mul_pow5_div_pow2(mp, i as u32, j);
        vm = mul_pow5_div_pow2(mm, i as u32, j);
        if q != 0 && (vp - 1) / 10 <= vm / 10 {
            j = q as i32 - 1 - (pow5bits(i + 1) - POW5_BITCOUNT);
            last_removed_digit = mul_pow5_div_pow2(mv, (i + 1) as u32, j) % 10;
        }
        if q <= 1 {
            // mv = 4 * m2 always has two trailing zero bits.
            vr_is_trailing_zeros = true;
            if accept_bounds {
                // mm = mv - 1 - mm_shift has one trailing zero bit iff mm_shift == 1.
                vm_is_trailing_zeros = mm_shift == 1;
            } else {
                // mp = mv + 2 always has one trailing zero bit.
                vp -= 1;
            }
        } else if q < 31 {
            vr_is_trailing_zeros = multiple_of_power_of_2(mv, q - 1);
        }
    }

    // Remove digits while the interval still holds a shorter decimal.
    let mut removed = 0;
    let output = if vm_is_trailing_zeros || vr_is_trailing_zeros {
        // The general case, about 4 % of values.
        while vp / 10 > vm / 10 {
            vm_is_trailing_zeros &= vm.is_multiple_of(10);
            vr_is_trailing_zeros &= last_removed_digit == 0;
            last_removed_digit = vr % 10;
            vr /= 10;
            vp /= 10;
            vm /= 10;
            removed += 1;
        }
        if vm_is_trailing_zeros {
            while vm.is_multiple_of(10) {
                vr_is_trailing_zeros &= last_removed_digit == 0;
                last_removed_digit = vr % 10;
                vr /= 10;
                vm /= 10;
                removed += 1;
            }
        }
        if vr_is_trailing_zeros && last_removed_digit == 5 && vr.is_multiple_of(2) {
            // The exact value ends in ...50..0: round to even.
            last_removed_digit = 4;
        }
        // Take vr + 1 if vr is outside the interval or the value rounds up.
        vr + u32::from(
            (vr == vm && (!accept_bounds || !vm_is_trailing_zeros)) || last_removed_digit >= 5,
        )
    } else {
        while vp / 10 > vm / 10 {
            last_removed_digit = vr % 10;
            vr /= 10;
            vp /= 10;
            vm /= 10;
            removed += 1;
        }
        vr + u32::from(vr == vm || last_removed_digit >= 5)
    };
    (output, e10 + removed)
}

/// Decimal notation of an `f32` PDF real.
#[derive(Default)]
pub(crate) struct RealBuffer {
    bytes: [u8; CAPACITY],
}

impl RealBuffer {
    /// Writes `value` with the fewest significant digits that read back as the
    /// same `f32`, byte for byte like `ryu` 1.0.23. Integral values keep a
    /// `.0`, so they stay PDF reals.
    ///
    /// Returns `None` where `ryu` writes exponent notation, which PDF reals do
    /// not allow: for magnitudes below 10⁻⁶ and for integral values with more
    /// than 13 digits.
    #[inline]
    pub(crate) fn format_finite(&mut self, value: f32) -> Option<&[u8]> {
        let bits = value.to_bits();
        let ieee_mantissa = bits & ((1 << MANTISSA_BITS) - 1);
        let ieee_exponent = (bits >> MANTISSA_BITS) & ((1 << EXPONENT_BITS) - 1);
        if ieee_exponent == (1 << EXPONENT_BITS) - 1 {
            return None;
        }

        let mut len = 0;
        if value.is_sign_negative() {
            self.bytes[0] = b'-';
            len = 1;
        }
        if ieee_exponent == 0 && ieee_mantissa == 0 {
            self.bytes[len..len + 3].copy_from_slice(b"0.0");
            return Some(&self.bytes[..len + 3]);
        }

        let (mantissa, exponent) = shortest(ieee_mantissa, ieee_exponent);
        let mut integer = IntegerBuffer::default();
        let digits = integer.format_unsigned(mantissa);
        let length = digits.len() as i32;
        // The decimal point follows this many digits: 10^(point-1) <= |value| < 10^point.
        let point = length + exponent;

        if exponent >= 0 {
            if point > MAX_INTEGRAL_DIGITS {
                return None;
            }
            // 1234e7 -> 12340000000.0
            let end = len + point as usize;
            self.bytes[len..len + digits.len()].copy_from_slice(digits);
            self.bytes[len + digits.len()..end].fill(b'0');
            self.bytes[end..end + 2].copy_from_slice(b".0");
            len = end + 2;
        } else if point > 0 {
            // 1234e-2 -> 12.34
            let (whole, fraction) = digits.split_at(point as usize);
            self.bytes[len..len + whole.len()].copy_from_slice(whole);
            len += whole.len();
            self.bytes[len] = b'.';
            len += 1;
            self.bytes[len..len + fraction.len()].copy_from_slice(fraction);
            len += fraction.len();
        } else {
            if -point > MAX_LEADING_ZEROS {
                return None;
            }
            // 1234e-6 -> 0.001234
            let zeros = -point as usize;
            self.bytes[len..len + 2].copy_from_slice(b"0.");
            len += 2;
            self.bytes[len..len + zeros].fill(b'0');
            len += zeros;
            self.bytes[len..len + digits.len()].copy_from_slice(digits);
            len += digits.len();
        }
        Some(&self.bytes[..len])
    }
}
