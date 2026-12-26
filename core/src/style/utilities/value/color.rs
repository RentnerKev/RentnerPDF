//! Theme and arbitrary colors with their opacity.

use super::length::is_bare_number;
use super::{Request, UtilityError, invalid, variable};
use crate::style::candidate::{Modifier, ValueSpec};
use crate::style::color::{Color, ColorError, Rgba, parse_color};
use crate::style::units::{Unit, parse_dimension};

/// Color value, or `Ok(None)` when the value is not a color (for multi-type roots).
pub(in crate::style::utilities) fn color(
    request: &Request<'_, '_>,
) -> Result<Option<Color>, UtilityError> {
    let base = match request.value {
        ValueSpec::Named("current") => Color::Current { alpha: 1.0 },
        ValueSpec::Named("transparent") => Color::Rgba(Rgba::TRANSPARENT),
        ValueSpec::Named("inherit") => {
            return Err(UtilityError::Unsupported(
                "`inherit` is implicit; omit the class".into(),
            ));
        }
        ValueSpec::Named(key) => match request.theme.color(key) {
            Some(color) => color,
            None => return Ok(None),
        },
        ValueSpec::None => return Ok(None),
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } => {
            if !matches!(request.hint(), None | Some("color")) {
                return Ok(None);
            }
            let raw = request.raw()?.unwrap_or_default();
            let is_url = raw
                .trim_start()
                .get(..4)
                .is_some_and(|start| start.eq_ignore_ascii_case("url("));
            match parse_color(&raw) {
                Ok(color) => color,
                // A CSS color PDF output does not support (`lab()`, `color()`,
                // …) says so; `url()` is a background image, not a color.
                Err(ColorError::Unsupported(message)) if !is_url => {
                    return Err(UtilityError::Unsupported(message));
                }
                // `text-(--x)` and `bg-(--x)` mean colors in Tailwind v4, and
                // `#…` is always one.
                Err(_)
                    if request.is_variable()
                        || request.hint() == Some("color")
                        || raw.trim_start().starts_with('#') =>
                {
                    return invalid(format!("`{raw}` is not a color"));
                }
                Err(_) => return Ok(None),
            }
        }
    };
    match alpha_modifier(request)? {
        Some(factor) => Ok(Some(base.with_alpha_factor(factor))),
        None => Ok(Some(base)),
    }
}

/// Opacity modifier `/50`, `/[0.35]`, `/[35%]`, `/(--alpha)`.
pub(in crate::style::utilities) fn alpha_modifier(
    request: &Request<'_, '_>,
) -> Result<Option<f32>, UtilityError> {
    let parse_fraction = |text: &str| -> Option<f32> {
        let dimension = parse_dimension(text)?;
        match dimension.unit {
            Unit::Number if (0.0..=1.0).contains(&dimension.value) => Some(dimension.value),
            Unit::Percent if (0.0..=100.0).contains(&dimension.value) => {
                Some(dimension.value / 100.0)
            }
            _ => None,
        }
    };
    let factor = match request.modifier {
        Modifier::None => return Ok(None),
        Modifier::Named(name) if is_bare_number(name) => name
            .parse::<f32>()
            .ok()
            .filter(|value| (0.0..=100.0).contains(value))
            .map(|value| value / 100.0),
        Modifier::Named(_) => None,
        Modifier::Arbitrary(text) => parse_fraction(text),
        Modifier::Variable(name) => variable(request.theme, name)
            .ok()
            .and_then(|value| parse_fraction(&value)),
    };
    factor.map_or_else(
        || invalid("bad opacity modifier"),
        |factor| Ok(Some(factor)),
    )
}
