//! The color, thickness and distance of the lines at a text.

use super::color::color;
use super::length::arbitrary_length;
use super::{Request, Resolved, border::pixels, invalid};
use crate::style::candidate::{Modifier, ValueSpec};
use crate::style::decl::{Decl, LengthOrAuto};

/// Color or thickness.
pub(super) fn decoration(request: &Request<'_, '_>) -> Resolved {
    let has_modifier = !matches!(request.modifier, Modifier::None);
    let thickness = |length| {
        Ok(vec![Decl::TextDecorationThickness(LengthOrAuto::Length(
            length,
        ))])
    };
    if !has_modifier
        && let ValueSpec::Named(name) = request.value
        && let Some(length) = pixels(name)
    {
        return thickness(length);
    }
    if let Some(color) = color(request)? {
        return Ok(vec![Decl::TextDecorationColor(color)]);
    }
    if !has_modifier
        && (matches!(request.value, ValueSpec::Arbitrary { .. })
            || matches!(request.hint(), Some("length" | "percentage")))
        && let Ok(length) = arbitrary_length(request)
        && !length.is_negative()
    {
        return thickness(length);
    }
    invalid("not a line style, a thickness or a color")
}

pub(super) fn underline_offset(request: &Request<'_, '_>) -> Resolved {
    let offset = match request.value {
        ValueSpec::Named(name) => pixels(name),
        ValueSpec::None => None,
        _ => Some(arbitrary_length(request)?),
    };
    match offset {
        Some(offset) => Ok(vec![Decl::TextUnderlineOffset(LengthOrAuto::Length(
            request.sign(offset),
        ))]),
        None => invalid("not an underline offset"),
    }
}
