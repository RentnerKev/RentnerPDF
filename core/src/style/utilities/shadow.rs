//! Values of the shadow utilities: `shadow-*`, `inset-shadow-*`, `ring-*`,
//! `inset-ring-*` and `ring-offset-*`.

use std::sync::Arc;

use super::value::{
    Request, Resolved, UtilityError, alpha_modifier, arbitrary_length, color, invalid,
    parse_length, pixels,
};
use crate::style::candidate::{Modifier, ValueSpec};
use crate::style::color::{Color, parse_color};
use crate::style::decl::Decl;
use crate::style::shadow::{Ring, ShadowDecl, ShadowList, ShadowSide, parse_shadows};
use crate::style::units::{Length, PT_PER_PX};

fn set(decl: ShadowDecl) -> Resolved {
    Ok(vec![Decl::Shadow(decl)])
}

fn shadows(request: &Request<'_, '_>, side: ShadowSide, text: &str) -> Resolved {
    let opacity = alpha_modifier(request)?;
    let mut shadows = parse_shadows(text, request.theme.units())?;
    for shadow in &mut shadows {
        if let Some(opacity) = opacity {
            shadow.color = match shadow.color {
                Color::Rgba(color) => Color::Rgba(crate::style::Rgba {
                    a: opacity,
                    ..color
                }),
                Color::Current { alpha } => Color::Current {
                    alpha: alpha * opacity,
                },
            };
        }
        // Tailwind writes `inset` in front of an arbitrary value.
        shadow.inset |= side == ShadowSide::Inset
            && !matches!(request.value, ValueSpec::None | ValueSpec::Named(_));
    }
    let shadows = shadows.into_boxed_slice();
    set(ShadowDecl::Shadows(
        side,
        Arc::new(ShadowList { shadows, opacity }),
    ))
}

/// A size of the theme, an arbitrary shadow, or the color of the shadows
/// that another class sets.
pub(super) fn shadow(request: &Request<'_, '_>, side: ShadowSide) -> Resolved {
    let namespace = match side {
        ShadowSide::Outer => "--shadow",
        ShadowSide::Inset => "--inset-shadow",
    };
    let size = match request.value {
        ValueSpec::Named("none") if matches!(request.modifier, Modifier::None) => {
            return set(ShadowDecl::Shadows(side, Arc::default()));
        }
        ValueSpec::None => request.theme.var(namespace),
        ValueSpec::Named(name) => request.theme.var(&format!("{namespace}-{name}")),
        // Without a type, Tailwind takes a variable for a shadow.
        ValueSpec::Variable { hint: None, .. } => {
            let text = request.raw()?.unwrap_or_default();
            return shadows(request, side, &text);
        }
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } => None,
    };
    if let Some(text) = size {
        return shadows(request, side, text);
    }
    if let Some(color) = shadow_color(request)? {
        return set(ShadowDecl::ShadowColor(side, Some(color)));
    }
    match request.raw()? {
        Some(text) => shadows(request, side, &text),
        None => invalid("neither a shadow of the theme nor a color"),
    }
}

/// [`color`] with the reason why shadows cannot inherit one.
fn shadow_color(request: &Request<'_, '_>) -> Result<Option<Color>, UtilityError> {
    if *request.value == ValueSpec::Named("inherit") {
        return Err(UtilityError::Unsupported(
            "shadows do not inherit a color; name it".into(),
        ));
    }
    color(request)
}

/// A width in whole pixels or an arbitrary one, which must not be negative.
fn width(request: &Request<'_, '_>) -> Result<Option<Length>, UtilityError> {
    if !matches!(request.modifier, Modifier::None) {
        return Ok(None);
    }
    Ok(match request.value {
        ValueSpec::Named(name) => pixels(name),
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } => {
            Some(arbitrary_length(request)?)
                .filter(|width| width.percent == 0.0 && !width.is_negative())
        }
        ValueSpec::None => None,
    })
}

/// The width or the color of a ring; `ring` alone has the theme's width.
pub(super) fn ring(request: &Request<'_, '_>, side: ShadowSide) -> Resolved {
    let default = |name: &str| {
        let value = (side == ShadowSide::Outer).then(|| request.theme.var(name));
        value.flatten()
    };
    let is_plain = matches!(request.modifier, Modifier::None);
    let width = match request.value {
        ValueSpec::None if is_plain => Some(
            default("--default-ring-width")
                .and_then(|width| parse_length(width, request.theme.units()))
                .unwrap_or(Length::pt(PT_PER_PX)),
        ),
        _ => match shadow_color(request)? {
            Some(color) => return set(ShadowDecl::RingColor(side, color)),
            None => width(request)?,
        },
    };
    let Some(width) = width else {
        return invalid("neither the width nor the color of a ring");
    };
    let color = default("--default-ring-color").and_then(|color| parse_color(color).ok());
    set(ShadowDecl::Ring(
        side,
        Ring {
            width,
            color: color.unwrap_or(Color::Current { alpha: 1.0 }),
        },
    ))
}

/// The width or the color of the gap between a box and its ring.
pub(super) fn ring_offset(request: &Request<'_, '_>) -> Resolved {
    if let Some(color) = shadow_color(request)? {
        return set(ShadowDecl::RingOffsetColor(color));
    }
    match width(request)? {
        Some(width) => set(ShadowDecl::RingOffset(width)),
        None => invalid("neither the width nor the color of a ring offset"),
    }
}
