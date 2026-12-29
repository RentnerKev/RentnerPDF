//! Values of the background utilities: colors, and the size and the position
//! of the image behind a box.

use super::value::{Request, Resolved, UtilityError, color, invalid};
use crate::style::background::{parse_place, parse_size};
use crate::style::candidate::{Modifier, ValueSpec};
use crate::style::decl::Decl;

/// `bg-red-500`, `bg-[#ff0000]`, `bg-[auto_10mm]`, `bg-[length:20mm]` and
/// `bg-[position:0_5mm]`. As in Tailwind, lengths without a hint are a
/// position.
pub(super) fn background(request: &Request<'_, '_>) -> Resolved {
    if let Some(value) = color(request)? {
        return Ok(vec![Decl::BackgroundColor(value)]);
    }
    let units = request.theme.units();
    let Some(text) = request.raw()? else {
        return invalid("not a theme color");
    };
    let decl = match request.hint() {
        Some("length" | "size" | "bg-size") => return size(request),
        Some("position" | "percentage") => return position(request),
        None => parse_place(&text, units).or_else(|| parse_size(&text, units)),
        Some(_) => None,
    };
    match decl {
        Some(_) if !matches!(request.modifier, Modifier::None) => {
            invalid("only a color takes a `/` modifier here")
        }
        Some(decl) => Ok(vec![decl]),
        None => Err(UtilityError::Unsupported(
            "a class cannot load an image; pass it as the `background` of the View, Page, Row or Cell, or use bg-linear-*, bg-radial-* or bg-conic-* for gradients".into(),
        )),
    }
}

/// `bg-size-[20mm_auto]`.
pub(super) fn size(request: &Request<'_, '_>) -> Resolved {
    match text(request)?.and_then(|text| parse_size(&text, request.theme.units())) {
        Some(decl) => Ok(vec![decl]),
        None => invalid("not a background size such as `[20mm_auto]` or `[50%]`"),
    }
}

/// `bg-position-[right_5mm_top_5mm]`.
pub(super) fn position(request: &Request<'_, '_>) -> Resolved {
    match text(request)?.and_then(|text| parse_place(&text, request.theme.units())) {
        Some(decl) => Ok(vec![decl]),
        None => invalid("not a background position such as `[center_10mm]` or `[25%_75%]`"),
    }
}

/// The text of an arbitrary value or a variable without a modifier.
fn text<'a>(
    request: &'a Request<'_, '_>,
) -> Result<Option<std::borrow::Cow<'a, str>>, UtilityError> {
    if !matches!(request.modifier, Modifier::None) {
        return invalid("only a color takes a `/` modifier here");
    }
    match request.value {
        ValueSpec::None | ValueSpec::Named(_) => Ok(None),
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } => request.raw(),
    }
}
