use super::{ReadError, ReadJson, Reader};

#[derive(Clone, Copy)]
pub(super) enum Number {
    Unsigned(u64),
    Signed(i64),
    Float(f64),
}

impl Number {
    pub(super) fn unexpected(self) -> String {
        match self {
            Self::Unsigned(value) => format!("integer `{value}`"),
            Self::Signed(value) => format!("integer `{value}`"),
            Self::Float(value) => format!("floating point `{}`", float_text(value)),
        }
    }

    pub(super) fn as_f64(self) -> f64 {
        match self {
            Self::Unsigned(value) => value as f64,
            Self::Signed(value) => value as f64,
            Self::Float(value) => value,
        }
    }
}

pub(super) fn float_text(value: f64) -> String {
    let shortest = format!("{:e}", value.abs());
    let Some((mantissa, exponent)) = shortest.split_once('e') else {
        return value.to_string();
    };
    let exponent = exponent.parse::<i32>().unwrap_or_default();
    let mut digits = mantissa.replace('.', "");
    let scale = exponent + 1 - digit_count(digits.len());
    if let Some(digit) = digits.as_bytes().last()
        && (digit - b'0') % 2 == 1
        && let Some(even) = even_midpoint(value, scale)
    {
        digits = even.to_string();
    }

    let point = scale + digit_count(digits.len());
    let digits = digits.trim_end_matches('0');
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if digits.is_empty() {
        return format!("{sign}0.0");
    }
    match point {
        -4..=0 => format!("{sign}0.{}{digits}", "0".repeat((-point) as usize)),
        1..=16 => {
            let point = point as usize;
            if point >= digits.len() {
                format!("{sign}{digits}{}.0", "0".repeat(point - digits.len()))
            } else {
                let (integer, fraction) = digits.split_at(point);
                format!("{sign}{integer}.{fraction}")
            }
        }
        _ => {
            let exponent = point - 1;
            let (leading, trailing) = digits.split_at(1);
            if trailing.is_empty() {
                format!("{sign}{leading}e{exponent:+}")
            } else {
                format!("{sign}{leading}.{trailing}e{exponent:+}")
            }
        }
    }
}

// The standard formatter may round a shortest decimal midpoint away from
// zero. The previous wire formatter chose an even last digit. A midpoint at
// decimal scale p is an odd multiple of 10^p / 2.
fn even_midpoint(value: f64, scale: i32) -> Option<u64> {
    let bits = value.to_bits();
    let biased_exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1 << 52) - 1);
    let significand = if biased_exponent == 0 {
        fraction
    } else {
        fraction | (1 << 52)
    };
    if significand == 0 {
        return None;
    }
    let zeros = significand.trailing_zeros();
    if biased_exponent.max(1) - 1075 + zeros as i32 != scale - 1 {
        return None;
    }
    let odd = significand >> zeros;
    let power = 5_u64.checked_pow(scale.unsigned_abs())?;
    let midpoint = if scale < 0 {
        odd.checked_mul(power)?
    } else if odd.is_multiple_of(power) {
        odd / power
    } else {
        return None;
    };
    Some(midpoint.div_ceil(2) & !1)
}

impl Reader<'_> {
    pub(super) fn number(&mut self) -> Result<Number, ReadError> {
        self.skip_ws();
        let token = NumberToken::scan::<false>(self.input, self.offset)?;
        let number = token.convert()?;
        self.offset = token.end;
        Ok(number)
    }

    pub(super) fn skip_number(&mut self) -> Result<(), ReadError> {
        self.skip_ws();
        let token = NumberToken::scan::<true>(self.input, self.offset)?;
        self.offset = token.end;
        Ok(())
    }

    fn typed_number(&mut self, expected: &str) -> Result<Number, ReadError> {
        match self.peek() {
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(self.invalid_type(expected)),
        }
    }
}

struct NumberToken<'a> {
    text: &'a [u8],
    negative: bool,
    integer: &'a [u8],
    fraction: &'a [u8],
    exponent_negative: bool,
    exponent: &'a [u8],
    end: usize,
}

impl<'a> NumberToken<'a> {
    fn scan<const RAW: bool>(input: &'a [u8], start: usize) -> Result<Self, ReadError> {
        let negative = input.get(start) == Some(&b'-');
        let mut end = start + usize::from(negative);
        let integer = if input.get(end) == Some(&b'0') {
            end += 1;
            if input.get(end).is_some_and(u8::is_ascii_digit) {
                return Err(number_error("invalid number", end + 1));
            }
            &input[end - 1..end]
        } else {
            required_digits::<RAW>(input, &mut end)?
        };
        let fraction = if input.get(end) == Some(&b'.') {
            end += 1;
            required_digits::<RAW>(input, &mut end)?
        } else {
            &[]
        };
        let mut exponent_negative = false;
        let exponent = if matches!(input.get(end), Some(b'e' | b'E')) {
            end += 1;
            if let Some(sign @ (b'+' | b'-')) = input.get(end) {
                exponent_negative = *sign == b'-';
                end += 1;
            }
            required_digits::<RAW>(input, &mut end)?
        } else {
            &[]
        };
        Ok(Self {
            text: &input[start..end],
            negative,
            integer,
            fraction,
            exponent_negative,
            exponent,
            end,
        })
    }

    fn convert(&self) -> Result<Number, ReadError> {
        let mut significand = 0;
        let kept = append_digits(&mut significand, self.integer);
        let dropped = self.integer.len() - kept;
        if dropped == 0 && self.fraction.is_empty() && self.exponent.is_empty() {
            return Ok(self.whole_number(significand));
        }

        // The small-decimal path needs the entire significand. Keep the
        // longest prefix that fits to detect overflow without an allocation.
        let kept_fraction = append_digits(&mut significand, self.fraction);
        let entire = dropped == 0 && kept_fraction == self.fraction.len();

        let mut exponent = 0_i32;
        for (index, &byte) in self.exponent.iter().enumerate() {
            let digit = i32::from(byte - b'0');
            match exponent
                .checked_mul(10)
                .and_then(|value| value.checked_add(digit))
            {
                Some(value) => exponent = value,
                None if significand == 0 || self.exponent_negative => {
                    return Ok(self.signed_float(0.0));
                }
                None => {
                    let offset = self.end - self.exponent.len() + index + 1;
                    return Err(number_error("number out of range", offset));
                }
            }
        }
        let exponent = if self.exponent_negative {
            -exponent
        } else {
            exponent
        };
        let scale = exponent.saturating_sub(digit_count(self.fraction.len()));
        if entire && significand < (1 << 53) && (-22..=22).contains(&scale) {
            let value = significand as f64;
            let power = POWERS_OF_TEN[scale.unsigned_abs() as usize];
            return Ok(self.signed_float(if scale < 0 {
                value / power
            } else {
                value * power
            }));
        }

        let out_of_range = || number_error("number out of range", self.end);
        let text = std::str::from_utf8(self.text).map_err(|_| out_of_range())?;
        let value = text.parse::<f64>().map_err(|_| out_of_range())?;
        if value.is_finite() {
            Ok(Number::Float(value))
        } else {
            Err(out_of_range())
        }
    }

    fn whole_number(&self, significand: u64) -> Number {
        if !self.negative {
            return Number::Unsigned(significand);
        }
        match significand {
            0 => Number::Float(-0.0),
            1..=0x7fff_ffff_ffff_ffff => Number::Signed(-(significand as i64)),
            0x8000_0000_0000_0000 => Number::Signed(i64::MIN),
            _ => self.signed_float(significand as f64),
        }
    }

    fn signed_float(&self, value: f64) -> Number {
        Number::Float(if self.negative { -value } else { value })
    }
}

fn required_digits<'a, const RAW: bool>(
    input: &'a [u8],
    end: &mut usize,
) -> Result<&'a [u8], ReadError> {
    let start = *end;
    while input.get(*end).is_some_and(u8::is_ascii_digit) {
        *end += 1;
    }
    if start != *end {
        Ok(&input[start..*end])
    } else if start < input.len() {
        Err(number_error("invalid number", start + 1))
    } else {
        let message = if RAW {
            "invalid number"
        } else {
            "EOF while parsing a value"
        };
        Err(number_error(message, start))
    }
}

fn append_digits(significand: &mut u64, digits: &[u8]) -> usize {
    for (index, &byte) in digits.iter().enumerate() {
        let digit = u64::from(byte - b'0');
        let Some(value) = significand
            .checked_mul(10)
            .and_then(|value| value.checked_add(digit))
        else {
            return index;
        };
        *significand = value;
    }
    digits.len()
}

fn digit_count(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

#[cold]
fn number_error(message: &str, offset: usize) -> ReadError {
    ReadError::new(message.into(), offset, true)
}

#[cold]
fn invalid_number(reader: &Reader<'_>, number: Number, expected: &str) -> ReadError {
    let kind = if matches!(number, Number::Float(_)) {
        "type"
    } else {
        "value"
    };
    reader.error(format!(
        "invalid {kind}: {}, expected {expected}",
        number.unexpected()
    ))
}

macro_rules! integer {
    ($($type:ty),+ $(,)?) => {$(
        impl ReadJson for $type {
            #[inline(never)]
            fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
                let expected = stringify!($type);
                let number = reader.typed_number(expected)?;
                let value = match number {
                    Number::Unsigned(value) => Self::try_from(value).ok(),
                    Number::Signed(value) => Self::try_from(value).ok(),
                    Number::Float(_) => None,
                }
                .ok_or_else(|| invalid_number(reader, number, expected))?;
                reader.end_scalar()?;
                Ok(value)
            }
        }
    )+};
}

integer!(i32, i64, u8, u16, u32, u64, usize);

impl ReadJson for f32 {
    #[inline(never)]
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        let number = reader.typed_number("f32")?;
        reader.end_scalar()?;
        Ok(match number {
            Number::Unsigned(value) => value as f32,
            Number::Signed(value) => value as f32,
            Number::Float(value) => value as f32,
        })
    }
}

impl ReadJson for f64 {
    #[inline(never)]
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        let number = reader.typed_number("f64")?;
        reader.end_scalar()?;
        Ok(number.as_f64())
    }
}

// 10^0 through 10^22 are exactly representable. A product or quotient
// with an exact integer significand therefore rounds once.
#[rustfmt::skip]
const POWERS_OF_TEN: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7,
    1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
    1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

#[cfg(test)]
mod tests {
    use super::super::from_slice;

    #[test]
    fn decimals_round_once_at_fast_path_boundaries() {
        for text in [
            "9007199254740991e-22",
            "9007199254740991e22",
            "9007199254740993e-22",
            "999999999999999999999999999999e-23",
            "1.234567890123456789e23",
            "2.4703282292062327e-324",
            "2.4703282292062328e-324",
            "1.7976931348623157e308",
            "-0.0",
            "-1e-500",
        ] {
            assert_eq!(
                from_slice::<f64>(text.as_bytes()).ok().map(f64::to_bits),
                text.parse::<f64>().ok().map(f64::to_bits),
                "{text}",
            );
        }
    }
}
