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
        let token = NumberToken::scan::<false>(self.input, self.position())?;
        let number = token.convert()?;
        self.offset = token.end;
        Ok(number)
    }

    pub(super) fn skip_number(&mut self) -> Result<(), ReadError> {
        let token = NumberToken::scan::<true>(self.input, self.position())?;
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

        // Retain the longest significand that fits in u64. The discarded
        // integer digits and retained fractional digits adjust its scale.
        let kept_fraction = append_digits(&mut significand, self.fraction);
        let mut scale = digit_count(dropped) - digit_count(kept_fraction);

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
        scale = scale.saturating_add(exponent);

        let mut value = significand as f64;
        if value == 0.0 {
            return Ok(self.signed_float(value));
        }
        if scale >= 0 {
            value *= POWERS_OF_TEN
                .get(scale as usize)
                .copied()
                .unwrap_or(f64::INFINITY);
            if value.is_infinite() {
                return Err(number_error("number out of range", self.end));
            }
        } else {
            while scale < -308 && value != 0.0 {
                value /= POWERS_OF_TEN[308];
                scale += 308;
            }
            if value != 0.0 {
                value /= POWERS_OF_TEN[scale.unsigned_abs() as usize];
            }
        }
        Ok(self.signed_float(value))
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

// Use the rounded decimal powers that the wire format has historically used.
// Computing powers by multiplying floats can change the result by a bit.
#[rustfmt::skip]
static POWERS_OF_TEN: [f64; 309] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7,
    1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
    1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22, 1e23,
    1e24, 1e25, 1e26, 1e27, 1e28, 1e29, 1e30, 1e31,
    1e32, 1e33, 1e34, 1e35, 1e36, 1e37, 1e38, 1e39,
    1e40, 1e41, 1e42, 1e43, 1e44, 1e45, 1e46, 1e47,
    1e48, 1e49, 1e50, 1e51, 1e52, 1e53, 1e54, 1e55,
    1e56, 1e57, 1e58, 1e59, 1e60, 1e61, 1e62, 1e63,
    1e64, 1e65, 1e66, 1e67, 1e68, 1e69, 1e70, 1e71,
    1e72, 1e73, 1e74, 1e75, 1e76, 1e77, 1e78, 1e79,
    1e80, 1e81, 1e82, 1e83, 1e84, 1e85, 1e86, 1e87,
    1e88, 1e89, 1e90, 1e91, 1e92, 1e93, 1e94, 1e95,
    1e96, 1e97, 1e98, 1e99, 1e100, 1e101, 1e102, 1e103,
    1e104, 1e105, 1e106, 1e107, 1e108, 1e109, 1e110, 1e111,
    1e112, 1e113, 1e114, 1e115, 1e116, 1e117, 1e118, 1e119,
    1e120, 1e121, 1e122, 1e123, 1e124, 1e125, 1e126, 1e127,
    1e128, 1e129, 1e130, 1e131, 1e132, 1e133, 1e134, 1e135,
    1e136, 1e137, 1e138, 1e139, 1e140, 1e141, 1e142, 1e143,
    1e144, 1e145, 1e146, 1e147, 1e148, 1e149, 1e150, 1e151,
    1e152, 1e153, 1e154, 1e155, 1e156, 1e157, 1e158, 1e159,
    1e160, 1e161, 1e162, 1e163, 1e164, 1e165, 1e166, 1e167,
    1e168, 1e169, 1e170, 1e171, 1e172, 1e173, 1e174, 1e175,
    1e176, 1e177, 1e178, 1e179, 1e180, 1e181, 1e182, 1e183,
    1e184, 1e185, 1e186, 1e187, 1e188, 1e189, 1e190, 1e191,
    1e192, 1e193, 1e194, 1e195, 1e196, 1e197, 1e198, 1e199,
    1e200, 1e201, 1e202, 1e203, 1e204, 1e205, 1e206, 1e207,
    1e208, 1e209, 1e210, 1e211, 1e212, 1e213, 1e214, 1e215,
    1e216, 1e217, 1e218, 1e219, 1e220, 1e221, 1e222, 1e223,
    1e224, 1e225, 1e226, 1e227, 1e228, 1e229, 1e230, 1e231,
    1e232, 1e233, 1e234, 1e235, 1e236, 1e237, 1e238, 1e239,
    1e240, 1e241, 1e242, 1e243, 1e244, 1e245, 1e246, 1e247,
    1e248, 1e249, 1e250, 1e251, 1e252, 1e253, 1e254, 1e255,
    1e256, 1e257, 1e258, 1e259, 1e260, 1e261, 1e262, 1e263,
    1e264, 1e265, 1e266, 1e267, 1e268, 1e269, 1e270, 1e271,
    1e272, 1e273, 1e274, 1e275, 1e276, 1e277, 1e278, 1e279,
    1e280, 1e281, 1e282, 1e283, 1e284, 1e285, 1e286, 1e287,
    1e288, 1e289, 1e290, 1e291, 1e292, 1e293, 1e294, 1e295,
    1e296, 1e297, 1e298, 1e299, 1e300, 1e301, 1e302, 1e303,
    1e304, 1e305, 1e306, 1e307, 1e308,
];
