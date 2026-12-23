//! Reads decimal numbers of PDF files and their fonts.
//!
//! `str::parse` brings tables and long arithmetic for every input into the
//! viewer's module, about 13 KB of its compressed download. Files hold short
//! numbers, for which one multiplication or division is exact.

const POWERS: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// The integers up to this one are exact in an `f64`.
const MAX_EXACT: u64 = 1 << 53;

/// Reads `[+-]digits[.digits][e[+-]digits]`, with a digit before or after the
/// point. The result is what `str::parse` returns for up to 19 digits of
/// which up to 19 follow the point, and otherwise off by a few units in the
/// last place. A number beyond the range of `f64` is infinite.
pub(crate) fn parse_decimal(text: &str) -> Option<f64> {
    let (is_negative, unsigned) = match text.as_bytes() {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        rest => (false, rest),
    };
    let mut digits = 0u64;
    let mut exponent = 0i32;
    let mut has_digits = false;
    let mut has_point = false;
    let mut rest = unsigned;
    while let [byte, tail @ ..] = rest {
        match byte {
            b'0'..=b'9' => {
                has_digits = true;
                let digit = u64::from(byte - b'0');
                match digits
                    .checked_mul(10)
                    .and_then(|digits| digits.checked_add(digit))
                {
                    Some(next) => {
                        digits = next;
                        exponent = exponent.saturating_sub(i32::from(has_point));
                    }
                    // No room for this digit. The ones after it would take
                    // the wrong place, but at most in the last bit.
                    None => exponent = exponent.saturating_add(i32::from(!has_point)),
                }
            }
            b'.' if !has_point => has_point = true,
            b'e' | b'E' if has_digits => {
                exponent = exponent.saturating_add(parse_exponent(tail)?);
                break;
            }
            _ => return None,
        }
        rest = tail;
    }
    if !has_digits {
        return None;
    }
    let value = scale(digits, exponent);
    Some(if is_negative { -value } else { value })
}

fn parse_exponent(text: &[u8]) -> Option<i32> {
    let (sign, digits) = match text {
        [b'-', rest @ ..] => (-1, rest),
        [b'+', rest @ ..] => (1, rest),
        rest => (1, rest),
    };
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0i32, |value, digit| {
        let digit = digit.checked_sub(b'0').filter(|&digit| digit < 10)?;
        Some(
            value
                .saturating_mul(10)
                .saturating_add(sign * i32::from(digit)),
        )
    })
}

/// `digits * 10^exponent`.
fn scale(digits: u64, exponent: i32) -> f64 {
    if digits == 0 {
        return 0.0;
    }
    let power = exponent.unsigned_abs() as usize;
    if digits <= MAX_EXACT
        && let Some(&power) = POWERS.get(power)
    {
        // Both operands are exact, so the result is rounded once.
        return if exponent < 0 {
            digits as f64 / power
        } else {
            digits as f64 * power
        };
    }
    if (-19..0).contains(&exponent) {
        return divide(digits, 10u64.pow(exponent.unsigned_abs()));
    }
    // The largest numbers have 309 digits. The smallest have 324 zeros, and
    // `digits` may bring 20 more.
    let mut value = digits as f64;
    let mut rest = power.min(400);
    while rest > 0 {
        let step = rest.min(22);
        rest -= step;
        if exponent < 0 {
            value /= POWERS[step];
        } else {
            value *= POWERS[step];
        }
    }
    value
}

/// The `f64` closest to a fraction. The quotient has at least 64 bits, and
/// its last one stands for the remainder, so the conversion rounds once.
fn divide(numerator: u64, denominator: u64) -> f64 {
    let shift = u128::from(numerator).leading_zeros();
    let numerator = u128::from(numerator) << shift;
    let denominator = u128::from(denominator);
    let quotient = numerator / denominator;
    let remainder = u128::from(numerator % denominator != 0);
    // An exact power of two.
    let unit = f64::from_bits(u64::from(1023 - shift) << 52);
    (quotient | remainder) as f64 * unit
}

/// `value` between `min` and `max`, and NaN for NaN, as `f64::clamp`, whose
/// check of the limits formats them for its message.
#[cfg(any(
    not(target_arch = "wasm32"),
    feature = "viewer",
    feature = "letterhead-redraw"
))]
pub(crate) fn clamp<T: PartialOrd>(value: T, min: T, max: T) -> T {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "the test numbers are valid")]
mod tests {
    use proptest::prelude::*;

    use super::{clamp, parse_decimal};

    /// The bits, so that `-0.0` is not `0.0`.
    fn bits(value: Option<f64>) -> Option<u64> {
        value.map(f64::to_bits)
    }

    #[test]
    fn reads_what_the_standard_library_reads() {
        for text in [
            "0",
            "-0",
            "+0.0",
            "1",
            "-1.5",
            ".5",
            "5.",
            "-.002",
            "+.75",
            "00012.50",
            "612.283",
            "841.889763779527",
            "0.30000000000000004",
            "9007199254740993",
            "9007199254740992",
            "18446744073709551615",
            "1844674407370955161.5",
            "0.1234567890123456789",
            "1e3",
            "1.5E-3",
            "2e+22",
            "1e400",
            "-1e400",
            "1e-400",
            "0e999999999999",
            "0.0000000001",
        ] {
            assert_eq!(bits(parse_decimal(text)), bits(text.parse().ok()), "{text}");
        }
        for text in [
            "", "+", "-", ".", "-.", "e5", "1e", "1e+", "1.2.3", "1-2", "--1", "1 ", "x",
        ] {
            assert_eq!(parse_decimal(text), None, "{text}");
            assert!(text.parse::<f64>().is_err(), "{text}");
        }
    }

    #[test]
    fn long_numbers_stay_close() {
        let zeros = "0".repeat(200);
        for text in [
            "3.14159265358979323846264338327950288",
            "123456789012345678901234567890.5",
            "1.7976931348623157e308",
            &format!("1{zeros}"),
            &format!("0.{zeros}123456789"),
        ] {
            let expected: f64 = text.parse().unwrap();
            let actual = parse_decimal(text).unwrap();
            assert!(
                (actual / expected - 1.0).abs() < 1e-14,
                "{text}: {actual} instead of {expected}"
            );
        }
    }

    proptest! {
        #[test]
        fn short_numbers_are_exact(text in "[+-]?[0-9]{1,10}(\\.[0-9]{0,9})?") {
            prop_assert_eq!(bits(parse_decimal(&text)), bits(text.parse().ok()));
        }

        #[test]
        fn nineteen_digits_are_exact(digits in any::<u64>(), places in 0usize..=19) {
            let digits = format!("{:020}", digits % 10_000_000_000_000_000_000);
            let (whole, fraction) = digits.split_at(20 - places);
            let text = format!("{whole}.{fraction}");
            prop_assert_eq!(bits(parse_decimal(&text)), bits(text.parse().ok()));
        }

        #[test]
        fn refuses_what_the_standard_library_refuses(text in "[-+.0-9e]{0,8}") {
            prop_assert_eq!(parse_decimal(&text).is_some(), text.parse::<f64>().is_ok());
        }
    }

    #[test]
    fn clamps_like_the_standard_library() {
        for value in [-1.0, 0.0, 0.25, 1.0, 2.0, f64::INFINITY, f64::NAN] {
            assert_eq!(
                clamp(value, 0.0, 1.0).to_bits(),
                value.clamp(0.0, 1.0).to_bits()
            );
        }
    }
}
