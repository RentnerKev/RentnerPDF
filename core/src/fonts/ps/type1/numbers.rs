//! The numbers of PostScript, as FreeType reads them.

use crate::fonts::ps::fixed::Fixed;

/// The value of a token that starts with `c` and reads as an integer.
pub(super) fn int_token(c: u8, content: &[u8]) -> Option<i64> {
    // Fractions are left to `decode_fixed`, for their precision.
    if (c.is_ascii_digit() || c == b'-') && !content.contains(&b'.') {
        decode_int(content)
    } else {
        None
    }
}

/// Decodes an integer, optionally with a radix as in `8#40`, as FreeType's
/// `PS_Conv_ToInt` and read-fonts read it.
fn decode_int(bytes: &[u8]) -> Option<i64> {
    let s = std::str::from_utf8(bytes).ok()?;
    if let Some(hash) = s.find('#')
        && (hash == 1 || hash == 2)
    {
        let radix = s
            .get(..hash)?
            .parse::<u32>()
            .ok()
            .filter(|radix| (2..=36).contains(radix))?;
        return i64::from_str_radix(s.get(hash + 1..)?, radix).ok();
    }
    s.parse::<i64>().ok()
}

/// Decodes the integer of digits and minus signs at `start`; returns it and
/// the position after it.
fn decode_int_prefix(bytes: &[u8], start: usize) -> Option<(i64, usize)> {
    let tail = bytes.get(start..)?;
    let end = tail
        .iter()
        .position(|&c| c != b'-' && !c.is_ascii_digit())
        .unwrap_or(tail.len());
    let int = decode_int(tail.get(..end)?)?;
    Some((int, start + end))
}

/// Decodes a real number scaled by `10^power_ten`, as FreeType's
/// `PS_Conv_ToFixed`.
pub(super) fn decode_fixed(bytes: &[u8], mut power_ten: i32) -> Option<Fixed> {
    const LIMIT: i32 = 0xCCC_CCCC;
    let mut index = 0;
    let first = *bytes.get(index)?;
    let sign = if first == b'-' || first == b'+' {
        index += 1;
        if first == b'-' { -1 } else { 1 }
    } else {
        1
    };
    let overflow = Some(Fixed::from_bits(0x7FFF_FFFF * sign));
    let mut integral = 0i32;
    if *bytes.get(index)? != b'.' {
        let (int, end) = decode_int_prefix(bytes, index)?;
        if int > 0x7FFF {
            return overflow;
        }
        integral = (int << 16) as i32;
        index = end;
    }
    let mut decimal = 0i32;
    let mut divider = 1i32;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        while let Some(&byte) = bytes.get(index) {
            if !byte.is_ascii_digit() {
                break;
            }
            let digit = i32::from(byte - b'0');
            if divider < LIMIT && decimal < LIMIT {
                decimal = decimal * 10 + digit;
                if integral == 0 && power_ten > 0 {
                    power_ten -= 1;
                } else {
                    divider *= 10;
                }
            }
            index += 1;
        }
    }
    if bytes.get(index).map(u8::to_ascii_lowercase) == Some(b'e') {
        index += 1;
        let (exponent, _) = decode_int_prefix(bytes, index)?;
        if exponent > 1000 {
            return overflow;
        } else if exponent < -1000 {
            // Underflow.
            return Some(Fixed::ZERO);
        }
        power_ten = power_ten.checked_add(exponent as i32)?;
    }
    if integral == 0 && decimal == 0 {
        return Some(Fixed::ZERO);
    }
    while power_ten > 0 {
        if integral >= LIMIT {
            return overflow;
        }
        integral = integral.wrapping_mul(10);
        if decimal >= LIMIT {
            if divider == 1 {
                return overflow;
            }
            divider /= 10;
        } else {
            decimal *= 10;
        }
        power_ten -= 1;
    }
    while power_ten < 0 {
        integral /= 10;
        if divider < LIMIT {
            divider *= 10;
        } else {
            decimal /= 10;
        }
        if integral == 0 && decimal == 0 {
            return Some(Fixed::ZERO);
        }
        power_ten += 1;
    }
    if decimal != 0 {
        decimal = (Fixed::from_bits(decimal) / Fixed::from_bits(divider)).to_bits();
        integral = integral.wrapping_add(decimal);
    }
    Some(Fixed::from_bits(integral.wrapping_mul(sign)))
}
