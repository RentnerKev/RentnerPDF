//! Values of the transform utilities: `rotate-*`, `scale-*`, `skew-*`,
//! `translate-*` and `origin-*`.

use std::borrow::Cow;

use super::value::{Request, Resolved, UtilityError, invalid, spacing_fraction_full, whole_number};
use crate::style::candidate::ValueSpec;
use crate::style::decl::Decl;
use crate::style::position::{parse_angle, parse_position};
use crate::style::transform::{Axis, TransformDecl};
use crate::style::values::{Quantity, eval_quantity, split_whitespace_top_level};

fn each_axis(axes: &[Axis], decl: impl Fn(Axis) -> TransformDecl) -> Resolved {
    Ok(axes
        .iter()
        .map(|axis| Decl::Transform(decl(*axis)))
        .collect())
}

/// The CSS text of an arbitrary value, a variable or the theme key
/// `--<namespace>-<name>`; `None` for other names.
fn css_text<'a>(
    request: &'a Request<'_, '_>,
    namespace: &str,
) -> Result<Option<Cow<'a, str>>, UtilityError> {
    match request.value {
        ValueSpec::None => invalid("a value is required"),
        ValueSpec::Named(name) => Ok(request
            .theme
            .var(&format!("--{namespace}-{name}"))
            .and_then(|value| request.theme.substitute(value))),
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } => request.raw(),
    }
}

/// Whole degrees (`rotate-45`) or an arbitrary angle (`rotate-[0.1turn]`),
/// clockwise.
fn angle(request: &Request<'_, '_>, namespace: &str) -> Result<f32, UtilityError> {
    let degrees = match css_text(request, namespace)? {
        Some(text) => match parse_angle(&text) {
            Some(degrees) => degrees,
            None if split_whitespace_top_level(&text).len() > 1 => {
                return Err(UtilityError::Unsupported(
                    "3D transforms are not supported".into(),
                ));
            }
            None => return invalid(format!("`{text}` is not an angle such as `17deg`")),
        },
        None => match whole_number(request) {
            Some(degrees) => degrees,
            None => return invalid("not whole degrees"),
        },
    };
    Ok(if request.negative { -degrees } else { degrees })
}

pub(super) fn rotate(request: &Request<'_, '_>) -> Resolved {
    let degrees = angle(request, "rotate")?;
    Ok(vec![Decl::Transform(TransformDecl::Rotate(degrees))])
}

pub(super) fn skew(request: &Request<'_, '_>, axes: &[Axis]) -> Resolved {
    let degrees = angle(request, "skew")?;
    each_axis(axes, |axis| TransformDecl::Skew(axis, degrees))
}

/// `1.5` or `150%`.
fn factor(request: &Request<'_, '_>, text: &str) -> Result<f32, UtilityError> {
    match eval_quantity(text, request.theme.units()) {
        Some(Quantity::Number(factor)) if factor.is_finite() => Ok(factor),
        Some(Quantity::Length(length)) if length.pt == 0.0 && length.em == 0.0 => {
            Ok(length.percent / 100.0)
        }
        _ => invalid(format!(
            "`{text}` is not a scale factor such as `1.5` or `150%`"
        )),
    }
}

/// Whole percentages (`scale-50`) or arbitrary factors (`scale-[1.5]`); a
/// negative factor mirrors the box.
pub(super) fn scale(request: &Request<'_, '_>, axes: &[Axis]) -> Resolved {
    let sign = if request.negative { -1.0 } else { 1.0 };
    let Some(text) = css_text(request, "scale")? else {
        return match whole_number(request) {
            Some(percent) => each_axis(axes, |axis| {
                TransformDecl::Scale(axis, sign * percent / 100.0)
            }),
            None => invalid("not a whole percentage"),
        };
    };
    let factors = match split_whitespace_top_level(&text).as_slice() {
        // Both axes at once take a value for each.
        [x, y] if axes.len() > 1 && !request.negative => [factor(request, x)?, factor(request, y)?],
        [_, _, _] => {
            return Err(UtilityError::Unsupported(
                "3D transforms are not supported".into(),
            ));
        }
        _ => [sign * factor(request, &text)?; 2],
    };
    each_axis(axes, |axis| {
        let [x, y] = factors;
        TransformDecl::Scale(axis, if axis == Axis::X { x } else { y })
    })
}

/// Like the insets: the spacing scale, `full` and fractions of the box.
pub(super) fn translate(request: &Request<'_, '_>, axes: &[Axis]) -> Resolved {
    let length = request.sign(spacing_fraction_full(request)?);
    each_axis(axes, |axis| TransformDecl::Translate(axis, length))
}

pub(super) fn origin(request: &Request<'_, '_>) -> Resolved {
    let position = css_text(request, "transform-origin")?.and_then(|text| {
        let words = split_whitespace_top_level(&text);
        // Unlike a CSS position, an origin has no distances from other sides.
        (words.len() <= 2)
            .then(|| parse_position(&words, request.theme.units()))
            .flatten()
    });
    match position {
        Some(position) => Ok(vec![Decl::Transform(TransformDecl::Origin(position))]),
        None => invalid("not a transform origin such as `top-left` or `[25%_75%]`"),
    }
}
