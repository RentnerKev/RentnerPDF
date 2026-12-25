//! Fonts, font sizes, line heights and letter spacing.

use std::borrow::Cow;
use std::sync::Arc;

use super::color::color;
use super::length::{arbitrary_length, parse_length, spacing, spacing_multiplier};
use super::{Request, Resolved, UtilityError, invalid, variable};
use crate::style::candidate::{Modifier, ValueSpec};
use crate::style::decl::{Decl, FontSizePairs, LineHeight, parse_font_stretch};
use crate::style::theme::{parse_font_family, parse_font_weight, parse_line_height};
use crate::style::units::Length;

pub(super) fn text(request: &Request<'_, '_>) -> Resolved {
    if let ValueSpec::Named(key) = request.value
        && let Some(token) = request.theme.text(key)
    {
        let mut decls = vec![Decl::FontSize(token.size)];
        let modifier_line_height = line_height_modifier(request)?;
        decls.push(Decl::FontSizePairs(Box::new(FontSizePairs {
            modifier_line_height,
            line_height: token.line_height,
            letter_spacing: token.letter_spacing,
            font_weight: token.font_weight,
        })));
        return Ok(decls);
    }
    if let Some(color) = color(request)? {
        return Ok(vec![Decl::Color(color)]);
    }
    let is_length_hint = matches!(
        request.hint(),
        Some("length" | "percentage" | "absolute-size" | "relative-size")
    );
    if matches!(request.value, ValueSpec::Arbitrary { .. }) || is_length_hint {
        let raw = request.raw()?.unwrap_or_default();
        if let Some(length) = parse_length(&raw, request.theme.units()) {
            // CSS rejects a negative font size. A `calc()` that only resolves
            // below zero at some parent sizes stays, and the cascade clamps it.
            if length.is_negative() {
                return invalid("a font size cannot be negative");
            }
            let modifier_line_height = line_height_modifier(request)?;
            return Ok(vec![
                Decl::FontSize(length),
                Decl::FontSizePairs(Box::new(FontSizePairs {
                    modifier_line_height,
                    ..FontSizePairs::default()
                })),
            ]);
        }
        return invalid(format!("`{raw}` is neither a color nor a font size"));
    }
    match request.value {
        ValueSpec::Named(key) => invalid(format!("`{key}` is neither a text size nor a color")),
        _ => invalid("a value is required"),
    }
}

/// `text-sm/6`, `text-sm/tight`, `text-sm/[1.3]`; `None` without a modifier.
fn line_height_modifier(request: &Request<'_, '_>) -> Result<Option<LineHeight>, UtilityError> {
    let units = request.theme.units();
    let parsed = match request.modifier {
        Modifier::None => return Ok(None),
        Modifier::Named(name) => request.theme.leading(name).or_else(|| {
            let multiplier = spacing_multiplier(name)?;
            request
                .theme
                .spacing()
                .map(|base| LineHeight::Length(base.scale(multiplier)))
        }),
        Modifier::Arbitrary(text) => parse_line_height(text, units),
        Modifier::Variable(name) => variable(request.theme, name)
            .ok()
            .and_then(|value| parse_line_height(&value, units)),
    };
    parsed.map_or_else(
        || invalid("bad line-height modifier"),
        |parsed| Ok(Some(parsed)),
    )
}

pub(super) fn font(request: &Request<'_, '_>) -> Resolved {
    match request.value {
        ValueSpec::Named(key) => {
            if let Some(weight) = request.theme.font_weight(key) {
                return Ok(vec![Decl::FontWeight(weight)]);
            }
            if let Some(family) = request
                .theme
                .font_family(key)
                .filter(|family| !family.is_empty())
            {
                return Ok(vec![Decl::FontFamily(Arc::clone(family))]);
            }
            invalid(format!("`{key}` is not a font weight or family"))
        }
        ValueSpec::None => invalid("a value is required"),
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } => {
            let raw = request.raw()?.unwrap_or_default();
            let wants_weight = matches!(request.hint(), Some("number" | "weight"));
            if let Some(weight) = parse_font_weight(&raw)
                && (wants_weight || !request.is_variable())
            {
                return Ok(vec![Decl::FontWeight(weight)]);
            }
            if wants_weight {
                return invalid(format!("`{raw}` is not a font weight"));
            }
            // An empty list would replace the inherited family, as a typed
            // `fontFamily` must not either.
            let families = parse_font_family(&raw);
            if families.is_empty() {
                return invalid("a font family is required");
            }
            Ok(vec![Decl::FontFamily(families)])
        }
    }
}

pub(super) fn leading(request: &Request<'_, '_>) -> Result<LineHeight, UtilityError> {
    match request.value {
        ValueSpec::Named("none") => Ok(LineHeight::Multiplier(1.0)),
        ValueSpec::Named(key) => {
            if let Some(line_height) = request.theme.leading(key) {
                return Ok(line_height);
            }
            spacing(request).map(LineHeight::Length)
        }
        ValueSpec::None => invalid("a value is required"),
        ValueSpec::Arbitrary { .. } | ValueSpec::Variable { .. } => {
            let raw = request.raw()?.unwrap_or_default();
            parse_line_height(&raw, request.theme.units())
                .map_or_else(|| invalid(format!("`{raw}` is not a line height")), Ok)
        }
    }
}

/// `font-stretch-condensed`, `font-stretch-75%`, `font-stretch-[66.6%]`.
pub(super) fn font_stretch(request: &Request<'_, '_>) -> Result<f32, UtilityError> {
    let raw: Cow<'_, str> = match request.value {
        ValueSpec::None => return invalid("a value is required"),
        ValueSpec::Named(key) => Cow::Borrowed(key),
        _ => request.raw()?.unwrap_or_default(),
    };
    parse_font_stretch(&raw).map_or_else(
        || {
            invalid(format!(
                "`{raw}` is not a font-stretch keyword or a percentage from 50% to 200%"
            ))
        },
        Ok,
    )
}

pub(super) fn tracking(request: &Request<'_, '_>) -> Result<Length, UtilityError> {
    match request.value {
        ValueSpec::Named(key) => request
            .theme
            .tracking(key)
            .map_or_else(|| invalid(format!("`{key}` is not a tracking value")), Ok),
        ValueSpec::None => invalid("a value is required"),
        _ => arbitrary_length(request),
    }
}
