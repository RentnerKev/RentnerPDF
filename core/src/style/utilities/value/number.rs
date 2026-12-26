//! Integers, numbers and percentages.

use std::borrow::Cow;

use super::length::is_bare_number;
use super::{Request, UtilityError, invalid};
use crate::style::candidate::ValueSpec;
use crate::style::units::{Unit, parse_dimension};

/// [`is_bare_number`] for a named value; arbitrary values and variables pass.
fn is_bare_number_if_named(request: &Request<'_, '_>) -> bool {
    match request.value {
        ValueSpec::Named(name) => is_bare_number(name),
        _ => true,
    }
}

fn numeric_text<'a>(request: &'a Request<'_, '_>) -> Result<Cow<'a, str>, UtilityError> {
    match request.value {
        ValueSpec::Named(name) => Ok(Cow::Borrowed(name)),
        ValueSpec::None => invalid("a value is required"),
        _ => Ok(request.raw()?.unwrap_or_default()),
    }
}

pub(super) fn integer(request: &Request<'_, '_>) -> Result<i32, UtilityError> {
    let text = numeric_text(request)?;
    text.trim()
        .parse::<i32>()
        .ok()
        .filter(|_| is_bare_number_if_named(request))
        .map_or_else(|| invalid(format!("`{text}` is not an integer")), Ok)
}

/// An integer negated by a `-` prefix; `-order-[-2147483648]` has no `i32`.
pub(super) fn signed_integer(request: &Request<'_, '_>, what: &str) -> Result<i32, UtilityError> {
    let value = integer(request)?;
    if !request.negative {
        return Ok(value);
    }
    value
        .checked_neg()
        .map_or_else(|| invalid(format!("{what} out of range")), Ok)
}

/// `45` in `rotate-45`: a whole number as Tailwind takes it, without its sign.
pub(in crate::style::utilities) fn whole_number(request: &Request<'_, '_>) -> Option<f32> {
    match request.value {
        ValueSpec::Named(name) if is_bare_number(name) => {
            name.parse::<u32>().ok().map(|number| number as f32)
        }
        _ => None,
    }
}

pub(super) fn number(request: &Request<'_, '_>) -> Result<f32, UtilityError> {
    let text = numeric_text(request)?;
    match parse_dimension(&text) {
        Some(dimension)
            if dimension.unit == Unit::Number
                && dimension.value >= 0.0
                && is_bare_number_if_named(request) =>
        {
            Ok(dimension.value)
        }
        _ => invalid(format!("`{text}` is not a non-negative number")),
    }
}

pub(super) fn number_or_one(request: &Request<'_, '_>) -> Result<f32, UtilityError> {
    if *request.value == ValueSpec::None {
        return Ok(1.0);
    }
    number(request)
}

/// `opacity-50` = 0.5; arbitrary `[0.35]` or `[35%]`.
pub(super) fn percentage_fraction(request: &Request<'_, '_>) -> Result<f32, UtilityError> {
    let text = numeric_text(request)?;
    let dimension = parse_dimension(&text).filter(|_| is_bare_number_if_named(request));
    let named = matches!(request.value, ValueSpec::Named(_));
    let value = match dimension {
        Some(dimension) if dimension.unit == Unit::Number && named => dimension.value / 100.0,
        Some(dimension) if dimension.unit == Unit::Number => dimension.value,
        Some(dimension) if dimension.unit == Unit::Percent => dimension.value / 100.0,
        _ => return invalid(format!("`{text}` is not an opacity")),
    };
    (0.0..=1.0)
        .contains(&value)
        .then_some(value)
        .map_or_else(|| invalid("opacity out of range"), Ok)
}

pub(super) fn line_count(request: &Request<'_, '_>) -> Result<u16, UtilityError> {
    let text = numeric_text(request)?;
    text.trim()
        .parse::<u16>()
        .ok()
        .filter(|count| (1..=1000).contains(count) && is_bare_number_if_named(request))
        .map_or_else(
            || invalid(format!("`{text}` is not a positive line count")),
            Ok,
        )
}
