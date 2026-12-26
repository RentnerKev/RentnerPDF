//! Lengths, spacing, fractions and box sizes.

use super::{Request, UtilityError, invalid};
use crate::style::candidate::{Modifier, ValueSpec};
use crate::style::decl::{AspectRatio, Size};
use crate::style::theme::parse_aspect_ratio;
use crate::style::units::{Length, PT_PER_PX, Unit, UnitContext, parse_dimension};
use crate::style::values::{Quantity, eval_quantity};

/// An arbitrary value or variable as a length: arbitrary lengths, `calc()`,
/// unitless zero.
pub(in crate::style::utilities) fn arbitrary_length(
    request: &Request<'_, '_>,
) -> Result<Length, UtilityError> {
    let raw = request.raw()?.unwrap_or_default();
    parse_length(&raw, request.theme.units())
        .map_or_else(|| invalid(format!("`{raw}` is not a length")), Ok)
}

/// A CSS length: dimensions, `calc()`/`min()`/`max()`/`clamp()`, unitless zero.
pub(crate) fn parse_length(text: &str, units: &UnitContext) -> Option<Length> {
    match eval_quantity(text, units)? {
        Quantity::Length(length) if length.is_finite() => Some(length),
        Quantity::Number(0.0) => Some(Length::ZERO),
        _ => None,
    }
}

/// Tailwind v4 spacing: any multiple of 0.25 times `--spacing`, `px`, `--spacing-*` keys.
pub(super) fn spacing(request: &Request<'_, '_>) -> Result<Length, UtilityError> {
    match request.value {
        ValueSpec::Named("px") => Ok(Length::pt(PT_PER_PX)),
        ValueSpec::Named(name) => {
            if let Some(length) = request.theme.spacing_named(name) {
                return Ok(length);
            }
            let Some(multiplier) = spacing_multiplier(name) else {
                return invalid(format!("`{name}` is not a spacing value"));
            };
            match request.theme.spacing().map(|base| base.scale(multiplier)) {
                Some(length) if length.is_finite() => Ok(length),
                Some(_) => invalid(format!("`{name}` is not a spacing value")),
                None => invalid("the theme has no --spacing"),
            }
        }
        ValueSpec::None => invalid("a value is required"),
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } => arbitrary_length(request),
    }
}

pub(super) fn spacing_multiplier(name: &str) -> Option<f32> {
    let dimension = parse_dimension(name)?;
    let value = dimension.value;
    (dimension.unit == Unit::Number
        && value >= 0.0
        && (value * 4.0).fract() == 0.0
        && is_bare_number(name))
    .then_some(value)
}

/// Whether a bare value is a number as Tailwind v4 takes it: spelled the
/// way `String(Number(value))` prints it, so `1.5` but not `+1.5`, `1e2`,
/// `.5`, `01` or `1.50`. Arbitrary values keep CSS syntax.
pub(in crate::style::utilities) fn is_bare_number(text: &str) -> bool {
    let (integer, fraction) = match text.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (text, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    digits(integer)
        && (integer == "0" || !integer.starts_with('0'))
        && fraction.is_none_or(|fraction| digits(fraction) && !fraction.ends_with('0'))
}

/// `w-1/2`: a fraction split by the modifier.
pub(super) fn fraction(request: &Request<'_, '_>) -> Option<Length> {
    let (ValueSpec::Named(numerator), Modifier::Named(denominator)) =
        (request.value, request.modifier)
    else {
        return None;
    };
    if !is_bare_number(numerator) || !is_bare_number(denominator) {
        return None;
    }
    let numerator: u32 = numerator.parse().ok()?;
    let denominator: u32 = denominator.parse().ok()?;
    (denominator > 0).then(|| Length::percent(numerator as f32 / denominator as f32 * 100.0))
}

pub(in crate::style::utilities) fn spacing_fraction_full(
    request: &Request<'_, '_>,
) -> Result<Length, UtilityError> {
    if let Some(length) = fraction(request) {
        return Ok(length);
    }
    if *request.value == ValueSpec::Named("full") {
        return Ok(Length::percent(100.0));
    }
    spacing(request)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SizeKind {
    Normal,
    Max,
}

pub(super) fn size(request: &Request<'_, '_>, kind: SizeKind) -> Result<Size, UtilityError> {
    if let Some(length) = fraction(request) {
        return Ok(Size::Length(length));
    }
    // `max-width: auto` is invalid CSS, and Tailwind has no `max-w-auto`.
    let auto = match request.value {
        ValueSpec::Named(value) => *value == "auto",
        ValueSpec::Arbitrary { value, .. } => value.as_ref() == "auto",
        ValueSpec::None | ValueSpec::Variable { .. } => false,
    };
    if auto && kind == SizeKind::Max {
        return invalid("`auto` is not a maximum size; use `none`");
    }
    if let ValueSpec::Named(name) = request.value {
        let keyword = match *name {
            "auto" => Some(Size::Auto),
            "full" => Some(Size::Length(Length::percent(100.0))),
            "min" => Some(Size::MinContent),
            "max" => Some(Size::MaxContent),
            "fit" => Some(Size::FitContent),
            "none" if kind == SizeKind::Max => Some(Size::None),
            _ => None,
        };
        if let Some(keyword) = keyword {
            return Ok(keyword);
        }
        if matches!(
            *name,
            "screen" | "svw" | "lvw" | "dvw" | "svh" | "lvh" | "dvh" | "lh"
        ) {
            return Err(UtilityError::Unsupported(
                "viewport units have no meaning on paper; use full or print units".into(),
            ));
        }
        if *name == "prose" {
            return Err(UtilityError::Unsupported(
                "`ch` widths are not supported".into(),
            ));
        }
        if let Some(length) = request.theme.container(name) {
            return Ok(Size::Length(length));
        }
    }
    if let ValueSpec::Arbitrary { value, .. } = request.value {
        match value.as_ref() {
            "min-content" => return Ok(Size::MinContent),
            "max-content" => return Ok(Size::MaxContent),
            "fit-content" => return Ok(Size::FitContent),
            "auto" => return Ok(Size::Auto),
            _ => {}
        }
    }
    spacing(request).map(Size::Length)
}

/// `aspect-3/2`, `aspect-8.5/11`: two multiples of 0.25 split by the
/// modifier, as Tailwind takes them.
pub(super) fn aspect_fraction(request: &Request<'_, '_>) -> Option<AspectRatio> {
    let (ValueSpec::Named(width), Modifier::Named(height)) = (request.value, request.modifier)
    else {
        return None;
    };
    spacing_multiplier(width)?;
    spacing_multiplier(height)?;
    parse_aspect_ratio(&format!("{width}/{height}"), request.theme.units())
}

pub(super) fn aspect_ratio(request: &Request<'_, '_>) -> Result<AspectRatio, UtilityError> {
    if let Some(ratio) = aspect_fraction(request) {
        return Ok(ratio);
    }
    match request.value {
        ValueSpec::None => invalid("a value is required"),
        ValueSpec::Named(key) => request.theme.aspect(key).map_or_else(
            || invalid(format!("`{key}` is not an aspect ratio such as `16/9`")),
            Ok,
        ),
        _ => {
            let raw = request.raw()?.unwrap_or_default();
            parse_aspect_ratio(&raw, request.theme.units())
                .map_or_else(|| invalid(format!("`{raw}` is not an aspect ratio")), Ok)
        }
    }
}
