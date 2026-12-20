//! Exact decimal numbers for the calculation rules, as XPath computes
//! with `xs:decimal`: no binary floating point, rounding half up.

use std::cmp::Ordering;
use std::fmt;

/// The most fraction digits that a decimal keeps.
const MAX_SCALE: u32 = 30;

/// A decimal number: `units` divided by ten to the power of `scale`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Decimal {
    units: i128,
    scale: u32,
}

fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r'])
}

fn power_of_ten(exponent: u32) -> Option<i128> {
    10_i128.checked_pow(exponent)
}

impl Decimal {
    pub(super) const ZERO: Self = Self { units: 0, scale: 0 };

    pub(super) const fn integer(value: i64) -> Self {
        Self {
            units: value as i128,
            scale: 0,
        }
    }

    /// The value of an `xs:decimal` without surrounding white space, such
    /// as `-12.50`; None for other text or more than 36 digits.
    pub(super) fn parse(text: &str) -> Option<Self> {
        let text = trim(text);
        let (negative, digits) = match text.as_bytes().first() {
            Some(b'-') => (true, &text[1..]),
            Some(b'+') => (false, &text[1..]),
            _ => (false, text),
        };
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        let all_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if whole.len() + fraction.len() == 0 || !all_digits(whole) || !all_digits(fraction) {
            return None;
        }
        let whole = whole.trim_start_matches('0');
        let fraction = fraction.trim_end_matches('0');
        if whole.len() + fraction.len() > 36 {
            return None;
        }
        let mut units: i128 = 0;
        for byte in whole.bytes().chain(fraction.bytes()) {
            units = units * 10 + i128::from(byte - b'0');
        }
        Some(Self {
            units: if negative { -units } else { units },
            scale: u32::try_from(fraction.len()).ok()?,
        })
    }

    /// The digits after the decimal point as the text writes them, trailing
    /// zeros included, as the rules on decimals count them.
    pub(super) fn fraction_digits(text: &str) -> usize {
        trim(text)
            .split_once('.')
            .map_or(0, |(_, fraction)| fraction.len())
    }

    /// Both values with the same scale.
    fn aligned(self, other: Self) -> Option<(i128, i128, u32)> {
        let scale = self.scale.max(other.scale);
        let left = self.units.checked_mul(power_of_ten(scale - self.scale)?)?;
        let right = other
            .units
            .checked_mul(power_of_ten(scale - other.scale)?)?;
        Some((left, right, scale))
    }

    pub(super) fn checked_add(self, other: Self) -> Option<Self> {
        let (left, right, scale) = self.aligned(other)?;
        Some(Self::new(left.checked_add(right)?, scale))
    }

    pub(super) fn checked_sub(self, other: Self) -> Option<Self> {
        let (left, right, scale) = self.aligned(other)?;
        Some(Self::new(left.checked_sub(right)?, scale))
    }

    pub(super) fn checked_mul(self, other: Self) -> Option<Self> {
        let units = self.units.checked_mul(other.units)?;
        let scale = self.scale.checked_add(other.scale)?;
        let value = Self::new(units, scale);
        if value.scale > MAX_SCALE {
            return Some(value.round(MAX_SCALE));
        }
        Some(value)
    }

    /// The value divided by ten to the power of `exponent`.
    pub(super) fn shifted_right(self, exponent: u32) -> Self {
        let value = Self::new(self.units, self.scale.saturating_add(exponent));
        if value.scale > MAX_SCALE {
            return value.round(MAX_SCALE);
        }
        value
    }

    /// The value without trailing fraction zeros.
    fn new(mut units: i128, mut scale: u32) -> Self {
        while scale > 0 && units % 10 == 0 {
            units /= 10;
            scale -= 1;
        }
        Self { units, scale }
    }

    /// Rounded to `digits` fraction digits, a half towards positive
    /// infinity, as XPath's `round()` does.
    pub(super) fn round(self, digits: u32) -> Self {
        if self.scale <= digits {
            return self;
        }
        let Some(divisor) = power_of_ten(self.scale - digits) else {
            return Self::ZERO;
        };
        let quotient = self.units.div_euclid(divisor);
        let remainder = self.units.rem_euclid(divisor);
        let up = remainder.saturating_mul(2) >= divisor;
        Self::new(quotient + i128::from(up), digits)
    }

    /// The same value with at least `digits` fraction digits, for showing
    /// amounts as invoices write them, such as `98.10`.
    pub(super) fn padded(self, digits: u32) -> Self {
        let units = digits
            .checked_sub(self.scale)
            .and_then(power_of_ten)
            .and_then(|factor| self.units.checked_mul(factor));
        match units {
            Some(units) => Self {
                units,
                scale: digits,
            },
            None => self,
        }
    }

    pub(super) fn abs(self) -> Self {
        Self {
            units: self.units.saturating_abs(),
            scale: self.scale,
        }
    }

    pub(super) fn is_negative(self) -> bool {
        self.units < 0
    }

    pub(super) fn is_zero(self) -> bool {
        self.units == 0
    }

    /// The sum of the values; None when one does not fit.
    pub(super) fn sum(values: impl IntoIterator<Item = Self>) -> Option<Self> {
        values
            .into_iter()
            .try_fold(Self::ZERO, |sum, value| sum.checked_add(value))
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Decimal {}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.aligned(*other) {
            Some((left, right, _)) => left.cmp(&right),
            // Values of very different magnitudes: the larger scale has no
            // more digits than 36, so the one that did not fit is larger.
            None => match (self.units.signum(), other.units.signum()) {
                (left, right) if left != right => left.cmp(&right),
                (sign, _) => {
                    let larger = self.scale < other.scale;
                    match (sign >= 0, larger) {
                        (true, true) | (false, false) => Ordering::Greater,
                        _ => Ordering::Less,
                    }
                }
            },
        }
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.units < 0 { "-" } else { "" };
        let digits = self.units.unsigned_abs().to_string();
        let scale = self.scale as usize;
        if scale == 0 {
            return write!(formatter, "{sign}{digits}");
        }
        let digits = format!("{digits:0>width$}", width = scale + 1);
        let (whole, fraction) = digits.split_at(digits.len() - scale);
        write!(formatter, "{sign}{whole}.{fraction}")
    }
}
