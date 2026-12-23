//! PostScript numbers: integers, radix numbers and reals.

use super::Token;
use crate::interpreter::syntax::reader::Reader;
use crate::number::parse_decimal;
use core::num::IntErrorKind;

/// Why a token that starts like a number is not one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Error {
    /// The token is a name, such as `-`, `1st` or `16#`.
    NotANumber,
    /// The number is out of range (PostScript's `limitcheck`).
    LimitCheck,
}

/// Parse a token of regular characters as a number.
pub(super) fn parse(token: &[u8]) -> Result<Token<'static>, Error> {
    let mut r = Reader::new(token);

    let has_sign = matches!(r.peek_byte(), Some(b'+' | b'-'));
    if has_sign {
        r.forward();
    }

    let digit_start = r.offset();
    r.forward_while(|b| b.is_ascii_digit());
    let has_digits = r.offset() > digit_start;

    if !has_sign && has_digits && r.peek_byte() == Some(b'#') {
        let base = ascii(&token[digit_start..r.offset()])?
            .parse::<u32>()
            .map_err(|_| Error::NotANumber)?;
        r.forward();

        return parse_radix(base, r.tail().unwrap_or_default());
    }

    let has_dot = r.peek_byte() == Some(b'.');
    if has_dot {
        r.forward();
        r.forward_while(|b| b.is_ascii_digit());
    }

    if !has_digits && !has_dot {
        return Err(Error::NotANumber);
    }

    let has_exponent = matches!(r.peek_byte(), Some(b'e' | b'E'));
    if has_exponent {
        r.forward();

        if matches!(r.peek_byte(), Some(b'+' | b'-')) {
            r.forward();
        }

        r.forward_while(|b| b.is_ascii_digit());
    }

    if !r.at_end() {
        return Err(Error::NotANumber);
    }

    let text = ascii(token)?;

    if has_dot || has_exponent {
        return real(text);
    }

    match text.parse::<i64>() {
        Ok(value) => Ok(Token::Integer(value)),
        // Integers beyond 64 bits become reals.
        Err(error)
            if matches!(
                error.kind(),
                IntErrorKind::PosOverflow | IntErrorKind::NegOverflow
            ) =>
        {
            real(text)
        }
        Err(_) => Err(Error::NotANumber),
    }
}

/// Parse the digits of a radix number such as `16#FFFE`, which may span 64 bits.
fn parse_radix(base: u32, digits: &[u8]) -> Result<Token<'static>, Error> {
    if !(2..=36).contains(&base)
        || digits.is_empty()
        || !digits.iter().all(|&b| char::from(b).is_digit(base))
    {
        return Err(Error::NotANumber);
    }

    let value = u64::from_str_radix(ascii(digits)?, base).map_err(|error| match error.kind() {
        IntErrorKind::PosOverflow => Error::LimitCheck,
        _ => Error::NotANumber,
    })?;

    // The 64 bits are read as two's complement, so `16#FFFFFFFFFFFFFFFF` is -1.
    Ok(Token::Integer(value as i64))
}

fn real(text: &str) -> Result<Token<'static>, Error> {
    let value = parse_decimal(text).ok_or(Error::NotANumber)?;

    if value.is_finite() {
        Ok(Token::Real)
    } else {
        Err(Error::LimitCheck)
    }
}

fn ascii(bytes: &[u8]) -> Result<&str, Error> {
    core::str::from_utf8(bytes).map_err(|_| Error::NotANumber)
}
