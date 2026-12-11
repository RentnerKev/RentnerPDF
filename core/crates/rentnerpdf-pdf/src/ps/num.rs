//! The number encodings of DICTs and charstrings, read as FreeType's
//! `cff_parse_*` functions do.

use super::Error;
use super::cursor::Cursor;
use super::fixed::Fixed;

/// Reads the integer that starts with `b0`.
pub(crate) fn parse_int(cursor: &mut Cursor<'_>, b0: u8) -> Result<i32, Error> {
    // b0 32..=246: b0 - 139; 247..=250: (b0 - 247) * 256 + b1 + 108;
    // 251..=254: -(b0 - 251) * 256 - b1 - 108; 28: i16; 29: i32.
    Ok(match b0 {
        32..=246 => i32::from(b0) - 139,
        247..=250 => (i32::from(b0) - 247) * 256 + i32::from(cursor.read::<u8>()?) + 108,
        251..=254 => -(i32::from(b0) - 251) * 256 - i32::from(cursor.read::<u8>()?) - 108,
        28 => i32::from(cursor.read::<i16>()?),
        29 => cursor.read::<i32>()?,
        _ => return Err(Error::InvalidNumber),
    })
}

/// The value FreeType returns for a real number that overflows.
const BCD_OVERFLOW: Fixed = Fixed::from_bits(0x7FFF_FFFF);
/// The value FreeType returns for a real number that underflows.
const BCD_UNDERFLOW: Fixed = Fixed::ZERO;
/// The digits accumulated before the exponent is increased instead.
const BCD_NUMBER_LIMIT: i32 = 0xCCC_CCCC;
/// The largest integral part of a result.
const BCD_INTEGER_LIMIT: i32 = 0x7FFF;

pub(crate) const POWER_TENS: [i32; 10] = [
    1,
    10,
    100,
    1000,
    10000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
];

/// The parts of a real number (binary coded decimal), from which values with
/// different scalings are computed.
#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub(crate) struct Bcd {
    /// The result, if an exponent overflowed or underflowed.
    error: Option<Fixed>,
    number: i32,
    sign: i32,
    exponent: i32,
    exponent_add: i32,
    integer_len: i32,
    fraction_len: i32,
}

impl Bcd {
    /// Reads the nibbles of a real number after its prefix byte 30.
    pub(crate) fn parse(cursor: &mut Cursor<'_>) -> Result<Self, Error> {
        enum Phase {
            Integer,
            Fraction,
            Exponent,
        }
        let mut phase = Phase::Integer;
        let mut sign = 1i32;
        let mut exponent_sign = 1i32;
        let mut number = 0i32;
        let mut exponent = 0i32;
        let mut exponent_add = 0i32;
        let mut integer_len = 0;
        let mut fraction_len = 0;
        // Nibbles: 0-9 digits, a '.', b 'E', c 'E-', d reserved, e '-', f end.
        'outer: loop {
            let byte = cursor.read::<u8>()?;
            for nibble in [byte >> 4, byte & 0xF] {
                match phase {
                    Phase::Integer => match nibble {
                        0x0..=0x9 => {
                            if number >= BCD_NUMBER_LIMIT {
                                exponent_add = exponent_add.wrapping_add(1);
                            } else if nibble != 0 || number != 0 {
                                number = number * 10 + i32::from(nibble);
                                integer_len += 1;
                            }
                        }
                        0xE => sign = -1,
                        0xA => phase = Phase::Fraction,
                        0xB => phase = Phase::Exponent,
                        0xC => {
                            phase = Phase::Exponent;
                            exponent_sign = -1;
                        }
                        _ => break 'outer,
                    },
                    Phase::Fraction => match nibble {
                        0x0..=0x9 => {
                            if nibble == 0 && number == 0 {
                                exponent_add = exponent_add.wrapping_sub(1);
                            } else if number < BCD_NUMBER_LIMIT && fraction_len < 9 {
                                number = number * 10 + i32::from(nibble);
                                fraction_len += 1;
                            }
                        }
                        0xB => phase = Phase::Exponent,
                        0xC => {
                            phase = Phase::Exponent;
                            exponent_sign = -1;
                        }
                        _ => break 'outer,
                    },
                    Phase::Exponent => match nibble {
                        0x0..=0x9 => {
                            // The exponent is limited arbitrarily.
                            if exponent > 1000 {
                                let error = if exponent_sign == -1 {
                                    BCD_UNDERFLOW
                                } else {
                                    BCD_OVERFLOW
                                };
                                return Ok(Self {
                                    error: Some(error),
                                    ..Self::default()
                                });
                            }
                            exponent = exponent * 10 + i32::from(nibble);
                        }
                        _ => break 'outer,
                    },
                }
            }
        }
        Ok(Self {
            error: None,
            number,
            sign,
            exponent: exponent * exponent_sign,
            exponent_add,
            integer_len,
            fraction_len,
        })
    }

    /// The value; `scale_by_1000` keeps more fractional precision, as
    /// FreeType does for BlueScale.
    pub(crate) fn value(&self, scale_by_1000: bool) -> Fixed {
        if let Some(error) = self.error {
            return error;
        }
        let mut number = self.number;
        if number == 0 {
            return Fixed::ZERO;
        }
        let mut exponent = self.exponent;
        let mut integer_len = self.integer_len;
        let mut fraction_len = self.fraction_len;
        exponent = exponent.wrapping_add(if scale_by_1000 {
            3i32.wrapping_add(self.exponent_add)
        } else {
            self.exponent_add
        });
        integer_len = integer_len.wrapping_add(exponent);
        fraction_len = fraction_len.wrapping_sub(exponent);
        if integer_len > 5 {
            return BCD_OVERFLOW;
        }
        if integer_len < -5 {
            return BCD_UNDERFLOW;
        }
        // Remove the digits that are not significant.
        if integer_len < 0 {
            number /= POWER_TENS[integer_len.unsigned_abs() as usize];
            fraction_len += integer_len;
        }
        // Only with a non-zero exponent.
        if fraction_len == 10 {
            number /= 10;
            fraction_len -= 1;
        }
        let mut result = if fraction_len > 0 {
            let divisor = power_ten(fraction_len);
            if number / divisor > BCD_INTEGER_LIMIT {
                0
            } else {
                (Fixed::from_bits(number) / Fixed::from_bits(divisor)).to_bits()
            }
        } else {
            number = number.wrapping_mul(power_ten(fraction_len.wrapping_neg()));
            if number > BCD_INTEGER_LIMIT {
                return BCD_OVERFLOW;
            }
            number << 16
        };
        if scale_by_1000 {
            // FreeType divides by 1000 when it reads the blue metrics.
            result = (Fixed::from_bits(result) / Fixed::from_i32(1000)).to_bits();
        }
        Fixed::from_bits(result.wrapping_mul(self.sign))
    }

    /// The value with a scaling (a power of ten) chosen to keep its
    /// precision, as FreeType reads the FontMatrix.
    pub(crate) fn dynamically_scaled_value(&self) -> (Fixed, i32) {
        if let Some(error) = self.error {
            return (error, 0);
        }
        let mut number = self.number;
        if number == 0 {
            return (Fixed::ZERO, 0);
        }
        let integer_len = self.integer_len;
        let mut fraction_len = self.fraction_len;
        let mut exponent = self.exponent.wrapping_add(self.exponent_add);
        fraction_len = fraction_len.wrapping_add(integer_len);
        exponent = exponent.wrapping_add(integer_len);
        let (result, scaling) = if fraction_len <= 5 {
            if number > BCD_INTEGER_LIMIT {
                (
                    Fixed::from_bits(number) / Fixed::from_bits(10),
                    exponent.wrapping_sub(fraction_len).wrapping_add(1),
                )
            } else {
                if exponent > 0 {
                    // Make the scaling as small as possible.
                    let new_fraction_len = exponent.min(5);
                    let shift = new_fraction_len - fraction_len;
                    if shift > 0 {
                        exponent -= new_fraction_len;
                        number = number.wrapping_mul(power_ten(shift));
                        if number > BCD_INTEGER_LIMIT {
                            number /= 10;
                            exponent += 1;
                        }
                    } else {
                        exponent = exponent.wrapping_sub(fraction_len);
                    }
                } else {
                    exponent = exponent.wrapping_sub(fraction_len);
                }
                (Fixed::from_bits(number << 16), exponent)
            }
        } else if number / power_ten(fraction_len - 5) > BCD_INTEGER_LIMIT {
            (
                Fixed::from_bits(number) / Fixed::from_bits(power_ten(fraction_len - 4)),
                exponent.wrapping_sub(4),
            )
        } else {
            (
                Fixed::from_bits(number) / Fixed::from_bits(power_ten(fraction_len - 5)),
                exponent.wrapping_sub(5),
            )
        };
        (
            Fixed::from_bits(result.to_bits().wrapping_mul(self.sign)),
            scaling,
        )
    }
}

/// `10^exponent` for the exponents the parsers compute, 0..=9.
fn power_ten(exponent: i32) -> i32 {
    usize::try_from(exponent)
        .ok()
        .and_then(|exponent| POWER_TENS.get(exponent))
        .copied()
        .unwrap_or(0)
}

/// Reads a number with a dynamic scaling, as FreeType reads the FontMatrix.
pub(crate) fn parse_fixed_dynamic(cursor: &mut Cursor<'_>) -> Result<(Fixed, i32), Error> {
    let b0 = cursor.read::<u8>()?;
    match b0 {
        30 => Ok(Bcd::parse(cursor)?.dynamically_scaled_value()),
        28 | 29 | 32..=254 => {
            let number = parse_int(cursor, b0)?;
            if number > BCD_INTEGER_LIMIT {
                let mut int_len = 10;
                for (len, &power) in POWER_TENS.iter().enumerate().skip(5) {
                    if number < power {
                        int_len = len;
                        break;
                    }
                }
                let scaling = if number - power_ten(int_len as i32 - 5) > BCD_INTEGER_LIMIT {
                    int_len - 4
                } else {
                    int_len - 5
                };
                Ok((
                    Fixed::from_bits(number) / Fixed::from_bits(power_ten(scaling as i32)),
                    scaling as i32,
                ))
            } else {
                Ok((Fixed::from_bits(number << 16), 0))
            }
        }
        _ => Err(Error::InvalidNumber),
    }
}
