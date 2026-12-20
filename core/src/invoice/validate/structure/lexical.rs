//! The lexical forms of the XML Schema 1.0 types that the invoice schemas
//! use, as the KoSIT Validator (Xerces) accepts them.

use super::schema::Lexical;

/// True when `text` is a value of the lexical type. The ASCII white space
/// of Rust is that of XML: XML does not allow a form feed.
pub(super) fn is_valid(lexical: Lexical, text: &str) -> bool {
    let value = text.trim_ascii();
    match lexical {
        Lexical::Text => true,
        Lexical::Decimal => decimal(value),
        Lexical::Date => date(value).is_some_and(timezone),
        Lexical::DateTime => date(value)
            .and_then(|rest| rest.strip_prefix('T'))
            .and_then(time)
            .is_some_and(timezone),
        Lexical::Time => time(value).is_some_and(timezone),
        Lexical::Boolean => matches!(value, "true" | "false" | "1" | "0"),
        Lexical::Base64 => base64(value),
        Lexical::Language => language(value),
        Lexical::Code3 => (1..=3).contains(&collapsed_len(value)),
    }
}

/// The characters of a value once its white space is collapsed.
fn collapsed_len(value: &str) -> usize {
    let mut length = 0;
    for (index, token) in value.split_ascii_whitespace().enumerate() {
        // Characters start at bytes other than UTF-8 continuation bytes.
        length += token.bytes().filter(|byte| byte & 0xC0 != 0x80).count() + usize::from(index > 0);
    }
    length
}

fn digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

/// `xs:decimal`: a sign, digits and a fraction, at least one digit.
fn decimal(value: &str) -> bool {
    let unsigned = value
        .strip_prefix('-')
        .or_else(|| value.strip_prefix('+'))
        .unwrap_or(value);
    let (integer, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    !(integer.is_empty() && fraction.is_empty()) && digits(integer) && digits(fraction)
}

/// Two digits at the start of `text` as a number, and the rest.
fn two_digits(text: &str) -> Option<(u32, &str)> {
    let (&[tens, ones], _) = text.as_bytes().split_first_chunk::<2>()?;
    if !tens.is_ascii_digit() || !ones.is_ascii_digit() {
        return None;
    }
    let number = u32::from(tens - b'0') * 10 + u32::from(ones - b'0');
    Some((number, text.get(2..)?))
}

/// A field of two digits up to `max`, followed by `separator`.
fn field(text: &str, max: u32, separator: char) -> Option<(u32, &str)> {
    let (number, rest) = two_digits(text)?;
    (number <= max).then_some((number, rest.strip_prefix(separator)?))
}

/// The year, month and day of `xs:date` at the start of `value`, and the
/// rest. XML Schema 1.0 has no year 0000, and a year of more than four
/// digits has no leading zero.
fn date(value: &str) -> Option<&str> {
    let unsigned = value.strip_prefix('-').unwrap_or(value);
    let length = unsigned.bytes().take_while(u8::is_ascii_digit).count();
    let (year, rest) = unsigned.split_at_checked(length)?;
    if length < 4 || (length > 4 && year.starts_with('0')) || year.bytes().all(|b| b == b'0') {
        return None;
    }
    let (month, rest) = field(rest.strip_prefix('-')?, 12, '-')?;
    let (day, rest) = two_digits(rest)?;
    (month >= 1 && day >= 1 && day <= days_in_month(year, month)).then_some(rest)
}

/// The days of a month of the proleptic Gregorian calendar; `year` is
/// digits.
fn days_in_month(year: &str, month: u32) -> u32 {
    match month {
        2 => {
            // The year modulo 400 decides whether it is a leap year.
            let rest = year
                .bytes()
                .fold(0, |rest, digit| (rest * 10 + u32::from(digit - b'0')) % 400);
            if rest.is_multiple_of(4) && (!rest.is_multiple_of(100) || rest == 0) {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The time of `xs:time` at the start of `value`, and the rest: 24:00:00
/// stands for the end of the day.
fn time(value: &str) -> Option<&str> {
    let (hour, rest) = field(value, 24, ':')?;
    let (minute, rest) = field(rest, 59, ':')?;
    let (second, mut rest) = two_digits(rest)?;
    let mut zero_fraction = true;
    if let Some(fraction) = rest.strip_prefix('.') {
        let length = fraction.bytes().take_while(u8::is_ascii_digit).count();
        let (digits, after) = fraction.split_at_checked(length)?;
        if digits.is_empty() {
            return None;
        }
        zero_fraction = digits.bytes().all(|b| b == b'0');
        rest = after;
    }
    let end_of_day = minute == 0 && second == 0 && zero_fraction;
    (second <= 59 && (hour < 24 || end_of_day)).then_some(rest)
}

/// An empty rest or a time zone: `Z` or an offset of up to 14 hours.
fn timezone(rest: &str) -> bool {
    offset_minutes(rest).is_some()
}

/// The offset of a time zone in minutes: `Z` or up to `+14:00` and
/// `-14:00`, 0 for an empty rest; None for other text.
fn offset_minutes(rest: &str) -> Option<i64> {
    if rest.is_empty() || rest == "Z" {
        return Some(0);
    }
    let (sign, offset) = match rest.split_at_checked(1)? {
        ("+", offset) => (1, offset),
        ("-", offset) => (-1, offset),
        _ => return None,
    };
    let (hour, minutes) = field(offset, 14, ':')?;
    let (minute, rest) = two_digits(minutes)?;
    (minute <= 59 && rest.is_empty() && (hour < 14 || minute == 0))
        .then(|| sign * i64::from(hour * 60 + minute))
}

/// The start of an `xs:date` in minutes from 1970-01-01T00:00Z, to compare
/// dates as XPath does. A date without a time zone counts as UTC, the
/// implicit time zone of the KoSIT Validator in CI. None for text that is
/// no date or a year beyond nine digits.
pub(in crate::invoice::validate) fn date_minutes(text: &str) -> Option<i64> {
    let value = text.trim_ascii();
    let rest = date(value)?;
    let offset = offset_minutes(rest)?;
    let date = &value[..value.len() - rest.len()];
    let (negative, date) = date
        .strip_prefix('-')
        .map_or((false, date), |date| (true, date));
    let mut fields = date.rsplitn(3, '-');
    let day: i64 = fields.next()?.parse().ok()?;
    let month: i64 = fields.next()?.parse().ok()?;
    let year = fields.next().filter(|year| year.len() <= 9)?;
    let year: i64 = year.parse().ok()?;
    // XML Schema 1.0 has no year 0: -0001 is the year before 0001.
    let year = if negative { 1 - year } else { year };
    // Days from the civil date in the proleptic Gregorian calendar.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let days = era * 146_097 + of_era - 719_468;
    Some(days * 1440 - offset)
}

/// The value of a Base64 character.
fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// `xs:base64Binary` as Xerces decodes it: white space anywhere, groups of
/// four characters, padding only at the end and without data bits after
/// the last character.
fn base64(value: &str) -> bool {
    let mut length = 0usize;
    let mut padding = 0usize;
    let mut last = 0;
    for byte in value.bytes().filter(|byte| !byte.is_ascii_whitespace()) {
        if byte == b'=' {
            padding += 1;
        } else if padding > 0 {
            return false;
        } else if let Some(bits) = base64_value(byte) {
            last = bits;
        } else {
            return false;
        }
        length += 1;
    }
    length.is_multiple_of(4)
        && match padding {
            0 => true,
            1 => last & 0x3 == 0,
            2 => last & 0xF == 0,
            _ => false,
        }
}

/// `xs:language`: letters, then parts of letters and digits, each of one to
/// eight characters.
fn language(value: &str) -> bool {
    value.split('-').enumerate().all(|(index, part)| {
        (1..=8).contains(&part.len())
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphabetic() || (index > 0 && byte.is_ascii_digit()))
    })
}
