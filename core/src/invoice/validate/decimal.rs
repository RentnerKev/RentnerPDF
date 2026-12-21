//! Exact decimal numbers for the calculation rules, as XPath computes
//! with `xs:decimal`: no binary floating point, rounding half up. A number
//! has up to [`DIGITS`] digits, far more than the amounts of any invoice;
//! the structure check reports longer numbers, and a result that needs
//! more digits is None, which the rules count as broken.

use std::cmp::Ordering;
use std::fmt::{self, Write};

/// The most digits of a decimal, those of its fraction included.
pub(super) const DIGITS: usize = 100;

/// A decimal number: its digits divided by ten to the power of `scale`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Decimal {
    /// The digits 0 to 9 of the magnitude, the lowest first.
    digits: [u8; DIGITS],
    scale: u32,
    /// False for zero.
    negative: bool,
}

fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r'])
}

/// The digits in order of magnitude, the highest first.
fn magnitude(digits: &[u8; DIGITS]) -> impl Iterator<Item = &u8> {
    digits.iter().rev()
}

impl Decimal {
    pub(super) const ZERO: Self = Self::integer(0);

    pub(super) const fn integer(mut value: u32) -> Self {
        let mut digits = [0; DIGITS];
        let mut place = 0;
        while value > 0 {
            digits[place] = (value % 10) as u8;
            value /= 10;
            place += 1;
        }
        Self {
            digits,
            scale: 0,
            negative: false,
        }
    }

    fn new(digits: [u8; DIGITS], scale: u32, negative: bool) -> Self {
        Self {
            digits,
            scale,
            negative: negative && digits != [0; DIGITS],
        }
    }

    /// The value of an `xs:decimal` without surrounding white space, such
    /// as `-12.50`; None for other text or more than [`DIGITS`] digits
    /// besides leading and trailing zeros.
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
        if whole.len() + fraction.len() > DIGITS {
            return None;
        }
        let mut digits = [0; DIGITS];
        let written = fraction.bytes().rev().chain(whole.bytes().rev());
        for (digit, byte) in digits.iter_mut().zip(written) {
            *digit = byte - b'0';
        }
        Some(Self::new(digits, fraction.len() as u32, negative))
    }

    /// Whether the decimal of `text` is below zero, and its digits without
    /// the sign and the zeros that do not count, as a part of the text:
    /// `+019.50` has `19.5`. Equal values have equal digits. None for text
    /// that is no decimal.
    pub(super) fn digits(text: &str) -> Option<(bool, &str)> {
        let negative = Self::parse(text)?.is_negative();
        let text = trim(text);
        let digits = text
            .strip_prefix(['-', '+'])
            .unwrap_or(text)
            .trim_start_matches('0');
        let digits = if digits.contains('.') {
            digits.trim_end_matches('0').trim_end_matches('.')
        } else {
            digits
        };
        Some((negative, digits))
    }

    /// The characters after the decimal point of the text as it is, as the
    /// rules on decimals count them: trailing zeros and white space
    /// included.
    pub(super) fn fraction_digits(text: &str) -> usize {
        text.split_once('.')
            .map_or(0, |(_, fraction)| fraction.chars().count())
    }

    /// The digits times ten to the power of `places`; None when they do
    /// not fit.
    fn shifted_up(&self, places: u32) -> Option<[u8; DIGITS]> {
        let places = (places as usize).min(DIGITS);
        let kept = DIGITS - places;
        if self.digits[kept..].iter().any(|&digit| digit != 0) {
            return None;
        }
        let mut digits = [0; DIGITS];
        digits[places..].copy_from_slice(&self.digits[..kept]);
        Some(digits)
    }

    /// The digits of both values with the same scale, and that scale. When
    /// one does not fit, it is the larger: Err with the order of the
    /// magnitudes.
    fn aligned(&self, other: &Self) -> Result<([u8; DIGITS], [u8; DIGITS], u32), Ordering> {
        let scale = self.scale.max(other.scale);
        let left = self
            .shifted_up(scale - self.scale)
            .ok_or(Ordering::Greater)?;
        let right = other
            .shifted_up(scale - other.scale)
            .ok_or(Ordering::Less)?;
        Ok((left, right, scale))
    }

    /// The sum of the values, or with `subtract` their difference; None
    /// when it does not fit.
    fn combined(self, other: Self, subtract: bool) -> Option<Self> {
        let (left, right, scale) = self.aligned(&other).ok()?;
        let other_negative = other.negative != subtract;
        // The larger magnitude first, so that a difference stays positive.
        let ((large, negative), (small, small_negative)) =
            if magnitude(&left).cmp(magnitude(&right)).is_lt() {
                ((right, other_negative), (left, self.negative))
            } else {
                ((left, self.negative), (right, other_negative))
            };
        let sign = if negative == small_negative { 1 } else { -1 };
        let mut digits = [0; DIGITS];
        let mut carry = 0_i8;
        for ((digit, &large), &small) in digits.iter_mut().zip(&large).zip(&small) {
            let sum = large as i8 + sign * small as i8 + carry;
            carry = sum.div_euclid(10);
            *digit = sum.rem_euclid(10) as u8;
        }
        (carry == 0).then(|| Self::new(digits, scale, negative))
    }

    pub(super) fn checked_add(self, other: Self) -> Option<Self> {
        self.combined(other, false)
    }

    pub(super) fn checked_sub(self, other: Self) -> Option<Self> {
        self.combined(other, true)
    }

    /// The exact product; None when it does not fit.
    pub(super) fn checked_mul(self, other: Self) -> Option<Self> {
        // At most 100 products of 81 in each.
        let mut sums = [0_u32; 2 * DIGITS];
        for (low, &left) in self.digits.iter().enumerate() {
            if left == 0 {
                continue;
            }
            for (sum, &right) in sums[low..].iter_mut().zip(&other.digits) {
                *sum += u32::from(left * right);
            }
        }
        let mut digits = [0; DIGITS];
        let mut carry = 0;
        for (place, sum) in sums.into_iter().enumerate() {
            let sum = sum + carry;
            carry = sum / 10;
            let digit = (sum % 10) as u8;
            match digits.get_mut(place) {
                Some(slot) => *slot = digit,
                None if digit != 0 => return None,
                None => {}
            }
        }
        Some(Self::new(
            digits,
            self.scale.checked_add(other.scale)?,
            self.negative != other.negative,
        ))
    }

    /// The value divided by ten to the power of `exponent`.
    pub(super) fn shifted_right(self, exponent: u32) -> Self {
        Self {
            scale: self.scale.saturating_add(exponent),
            ..self
        }
    }

    /// Rounded to `digits` fraction digits, a half towards positive
    /// infinity, as XPath's `round()` does.
    pub(super) fn round(self, digits: u32) -> Self {
        let Some(dropped) = self.scale.checked_sub(digits).filter(|&count| count > 0) else {
            return self;
        };
        let dropped = dropped as usize;
        let at = |place: usize| self.digits.get(place).copied().unwrap_or(0);
        let half = at(dropped - 1);
        let more = self
            .digits
            .iter()
            .take(dropped - 1)
            .any(|&digit| digit != 0);
        let up = if self.negative {
            half > 5 || half == 5 && more
        } else {
            half >= 5
        };
        let mut rounded = [0; DIGITS];
        let mut carry = u8::from(up);
        for (place, digit) in rounded.iter_mut().enumerate() {
            let sum = at(place.saturating_add(dropped)) + carry;
            carry = sum / 10;
            *digit = sum % 10;
        }
        Self::new(rounded, digits, self.negative)
    }

    /// The same value with at least `digits` fraction digits, for showing
    /// amounts as invoices write them, such as `98.10`.
    pub(super) fn padded(self, digits: u32) -> Self {
        match digits
            .checked_sub(self.scale)
            .and_then(|places| self.shifted_up(places))
        {
            Some(shifted) => Self {
                digits: shifted,
                scale: digits,
                ..self
            },
            None => self,
        }
    }

    pub(super) fn abs(self) -> Self {
        Self {
            negative: false,
            ..self
        }
    }

    pub(super) fn is_negative(self) -> bool {
        self.negative
    }

    pub(super) fn is_zero(self) -> bool {
        self.digits == [0; DIGITS]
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
        if self.negative != other.negative {
            return other.negative.cmp(&self.negative);
        }
        let order = match self.aligned(other) {
            Ok((left, right, _)) => magnitude(&left).cmp(magnitude(&right)),
            Err(order) => order,
        };
        if self.negative {
            order.reverse()
        } else {
            order
        }
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            formatter.write_char('-')?;
        }
        let scale = self.scale as usize;
        let length = self
            .digits
            .iter()
            .rposition(|&digit| digit != 0)
            .map_or(0, |top| top + 1)
            .max(scale + 1);
        for place in (0..length).rev() {
            if place + 1 == scale {
                formatter.write_char('.')?;
            }
            let digit = self.digits.get(place).copied().unwrap_or(0);
            formatter.write_char(char::from(b'0' + digit))?;
        }
        Ok(())
    }
}
