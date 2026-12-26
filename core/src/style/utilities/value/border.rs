//! Borders, outlines and corner radii.

use super::color::color;
use super::length::{arbitrary_length, is_bare_number, parse_length};
use super::{Request, Resolved, UtilityError, each_side, invalid};
use crate::style::candidate::{Modifier, ValueSpec};
use crate::style::decl::{Decl, Side};
use crate::style::units::{Length, PT_PER_PX};

/// `2` in `border-2`: a whole number of CSS pixels.
pub(in crate::style::utilities) fn pixels(name: &str) -> Option<Length> {
    let pixels = name.parse::<u16>().ok().filter(|_| is_bare_number(name))?;
    Some(Length::pt(f32::from(pixels) * PT_PER_PX))
}

/// The width of `border`, `border-2` and their like for outlines.
fn line_width(request: &Request<'_, '_>) -> Option<Length> {
    match request.value {
        _ if !matches!(request.modifier, Modifier::None) => None,
        ValueSpec::None => Some(Length::pt(PT_PER_PX)),
        ValueSpec::Named(name) => pixels(name),
        _ => None,
    }
}

/// Width or color. An outline has no percentages: there is no box they
/// could refer to.
pub(super) fn outline(request: &Request<'_, '_>) -> Resolved {
    if let Some(width) = line_width(request) {
        return Ok(vec![Decl::OutlineWidth(width)]);
    }
    if let Some(color) = color(request)? {
        return Ok(vec![Decl::OutlineColor(color)]);
    }
    if matches!(request.modifier, Modifier::None)
        && (matches!(request.value, ValueSpec::Arbitrary { .. })
            || matches!(request.hint(), Some("length" | "line-width")))
        && let Ok(width) = arbitrary_length(request)
        && width.percent == 0.0
        && !width.is_negative()
    {
        return Ok(vec![Decl::OutlineWidth(width)]);
    }
    invalid("not an outline width or color")
}

pub(super) fn border(request: &Request<'_, '_>, sides: &'static [Side]) -> Resolved {
    let width = line_width(request);
    if let Some(width) = width {
        return Ok(each_side(sides, |side| Decl::BorderWidth(side, width)));
    }
    if let Some(color) = color(request)? {
        return Ok(each_side(sides, |side| Decl::BorderColor(side, color)));
    }
    if matches!(request.value, ValueSpec::Arbitrary { .. })
        || matches!(request.hint(), Some("length" | "line-width"))
    {
        let raw = request.raw()?.unwrap_or_default();
        if let Some(width) = parse_length(&raw, request.theme.units()) {
            // Like `border-2/50`: only a color takes a `/` modifier.
            if !matches!(request.modifier, Modifier::None) {
                return invalid("a border width does not take a `/` modifier");
            }
            return Ok(each_side(sides, |side| Decl::BorderWidth(side, width)));
        }
    }
    invalid("not a border width or color")
}

/// The width of the lines between children.
pub(super) fn divide_width(request: &Request<'_, '_>) -> Result<Length, UtilityError> {
    match (line_width(request), request.value) {
        (Some(width), _) => Ok(width),
        (None, ValueSpec::None | ValueSpec::Named(_)) => invalid("not a line width"),
        (None, _) => arbitrary_length(request),
    }
}

pub(super) fn radius(request: &Request<'_, '_>) -> Result<Length, UtilityError> {
    match request.value {
        ValueSpec::None => Ok(request
            .theme
            .default_radius()
            .or_else(|| request.theme.radius("sm"))
            .unwrap_or(Length::ZERO)),
        ValueSpec::Named("none") => Ok(Length::ZERO),
        // `calc(infinity * 1px)`; layout clamps radii to half the shorter side.
        ValueSpec::Named("full") => Ok(Length::pt(f32::INFINITY)),
        ValueSpec::Named(key) => request
            .theme
            .radius(key)
            .map_or_else(|| invalid(format!("`{key}` is not a radius")), Ok),
        _ => arbitrary_length(request),
    }
}
