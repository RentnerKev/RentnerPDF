//! Values of the gradient utilities: `bg-linear-*`, `bg-radial-*`,
//! `bg-conic-*`, `from-*`, `via-*` and `to-*`.

use std::sync::Arc;

use super::value::{
    Request, Resolved, UtilityError, arbitrary_length, color, invalid, is_bare_number, variable,
};
use crate::style::candidate::{Modifier, ValueSpec};
use crate::style::color::{Color, Interpolation};
use crate::style::decl::Decl;
use crate::style::gradient::{
    GradientError, GradientFunction, GradientImage, GradientShape, GradientStop, LinearDirection,
    StopColor, parse_gradient, parse_interpolation, parse_named_interpolation,
};
use crate::style::units::Length;

impl From<GradientError> for UtilityError {
    fn from(error: GradientError) -> Self {
        match error {
            GradientError::Invalid(message) => Self::InvalidValue(message),
            GradientError::Unsupported(message) => Self::Unsupported(message),
        }
    }
}

fn background_image(image: GradientImage) -> Vec<Decl> {
    vec![Decl::BackgroundImage(Some(Arc::new(image)))]
}

/// `to-r`, `to-tl` and their like.
fn direction(name: &str) -> Option<LinearDirection> {
    let (x, y) = match name {
        "to-t" => (0, -1),
        "to-tr" => (1, -1),
        "to-r" => (1, 0),
        "to-br" => (1, 1),
        "to-b" => (0, 1),
        "to-bl" => (-1, 1),
        "to-l" => (-1, 0),
        "to-tl" => (-1, -1),
        _ => return None,
    };
    Some(LinearDirection::Towards { x, y })
}

/// `45` in `bg-linear-45`: whole degrees.
fn degrees(request: &Request<'_, '_>, name: &str) -> Option<f32> {
    let degrees = name.parse::<u32>().ok().filter(|_| is_bare_number(name))? as f32;
    Some(if request.negative { -degrees } else { degrees })
}

/// The color space of `bg-linear-to-r/oklch`; OKLab without a modifier.
fn interpolation(request: &Request<'_, '_>) -> Result<Interpolation, UtilityError> {
    Ok(match request.modifier {
        Modifier::None => Interpolation::OKLAB,
        Modifier::Named(name) => parse_named_interpolation(name)?,
        Modifier::Arbitrary(text) => parse_interpolation(text)?,
        Modifier::Variable(name) => parse_interpolation(&variable(request.theme, name)?)?,
    })
}

pub(super) fn gradient(request: &Request<'_, '_>, function: GradientFunction) -> Resolved {
    if let ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } = request.value {
        if !matches!(request.modifier, Modifier::None) {
            return invalid("write the color space into the value, as in `[to_right_in_oklch]`");
        }
        let raw = request.raw()?.unwrap_or_default();
        let mut image = parse_gradient(&raw, function, request.theme.units())?;
        if request.negative {
            // Tailwind negates a value that is an angle and nothing else.
            match &mut image.shape {
                GradientShape::Linear(LinearDirection::Angle(angle))
                    if image.stops.is_empty() && image.interpolation.is_none() =>
                {
                    *angle = -*angle;
                }
                _ => return invalid("only an angle can be negative"),
            }
        }
        return Ok(background_image(image));
    }
    let name = match request.value {
        ValueSpec::Named(name) => Some(*name),
        _ => None,
    };
    let shape = match (function, name) {
        (GradientFunction::Linear, Some(name)) => match direction(name) {
            Some(direction) if !request.negative => Some(direction),
            _ => degrees(request, name).map(LinearDirection::Angle),
        }
        .map(GradientShape::Linear),
        (GradientFunction::Conic, Some(name)) => match function.initial_shape() {
            GradientShape::Conic { center, .. } => {
                degrees(request, name).map(|from| GradientShape::Conic { from, center })
            }
            _ => None,
        },
        (GradientFunction::Radial | GradientFunction::Conic, None) if !request.negative => {
            Some(function.initial_shape())
        }
        _ => None,
    };
    let Some(shape) = shape else {
        return invalid(match function {
            GradientFunction::Linear => "not a direction such as `to-r` or whole degrees",
            GradientFunction::Radial => "not a radial gradient; use an arbitrary value",
            GradientFunction::Conic => "not whole degrees",
        });
    };
    Ok(background_image(GradientImage {
        shape,
        interpolation: Some(interpolation(request)?),
        stops: Box::default(),
    }))
}

/// `bg-gradient-to-r`, which takes neither angles nor a color space.
pub(super) fn gradient_alias(request: &Request<'_, '_>) -> Resolved {
    match request.value {
        ValueSpec::Named(name) => match direction(name) {
            Some(direction) => Ok(background_image(GradientImage {
                shape: GradientShape::Linear(direction),
                interpolation: Some(Interpolation::OKLAB),
                stops: Box::default(),
            })),
            None => invalid("not a direction such as `to-r`"),
        },
        _ => invalid("not a direction such as `to-r`; use bg-linear-*"),
    }
}

/// The parsed `color` of a stop utility, with what its text says about
/// mixing it.
fn stop_color(request: &Request<'_, '_>, color: Color) -> Result<StopColor, UtilityError> {
    let mut stop = match request.value {
        ValueSpec::Named("current") => StopColor::new(color, "currentcolor"),
        ValueSpec::Named("transparent") => StopColor::new(color, "transparent"),
        ValueSpec::Named(key) => {
            let text = request.theme.var(&format!("--color-{key}"));
            StopColor::new(color, text.unwrap_or_default())
        }
        _ => StopColor::new(color, &request.raw()?.unwrap_or_default()),
    };
    // An opacity modifier becomes a `color-mix()`.
    stop.is_legacy &= matches!(request.modifier, Modifier::None);
    Ok(stop)
}

pub(super) fn gradient_stop(request: &Request<'_, '_>, stop: GradientStop) -> Resolved {
    let has_modifier = !matches!(request.modifier, Modifier::None);
    if stop == GradientStop::Via && *request.value == ValueSpec::Named("none") && !has_modifier {
        return Ok(vec![Decl::GradientColor(stop, None)]);
    }
    if let Some(color) = color(request)? {
        let color = stop_color(request, color)?;
        return Ok(vec![Decl::GradientColor(stop, Some(Box::new(color)))]);
    }
    let position = match request.value {
        _ if has_modifier => None,
        ValueSpec::Named(name) => name
            .strip_suffix('%')
            .filter(|number| is_bare_number(number))
            .and_then(|number| number.parse::<u16>().ok())
            .map(|percent| Length::percent(f32::from(percent))),
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. }
            if matches!(request.hint(), None | Some("length" | "percentage")) =>
        {
            Some(arbitrary_length(request)?)
        }
        _ => None,
    };
    match position {
        Some(position) => Ok(vec![Decl::GradientPosition(stop, position)]),
        None => invalid("neither a color nor a position such as `10%`"),
    }
}
