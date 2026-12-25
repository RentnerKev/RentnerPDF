//! Value resolution for functional utilities.

use std::borrow::Cow;
use std::sync::Arc;

use super::gradient::{gradient, gradient_alias, gradient_stop};
use super::table::Emit;
use crate::style::candidate::{Modifier, ValueSpec};
use crate::style::color::{Color, ColorError, Rgba, parse_color};
use crate::style::decl::{
    AspectRatio, Corner, Decl, FontSizePairs, GridLine, GridTemplate, LengthOrAuto, LineHeight,
    Overflow, Side, Size, Track, TrackBreadth, parse_font_stretch,
};
use crate::style::theme::{
    Theme, parse_aspect_ratio, parse_font_family, parse_font_weight, parse_line_height,
};
use crate::style::units::{Length, PT_PER_PX, Unit, UnitContext, parse_dimension};
use crate::style::values::{
    Quantity, eval_quantity, function_arguments, split_top_level, split_whitespace_top_level,
};

/// Grid tracks after `repeat()` expansion.
pub(crate) const MAX_GRID_TRACKS: usize = 1_000;

/// Why a utility did not resolve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UtilityError {
    /// No utility with this name.
    NotFound,
    /// The root exists but the value is not valid for it.
    InvalidValue(String),
    /// Valid Tailwind, not implemented for paper.
    Unsupported(String),
}

pub(super) type Resolved = Result<Vec<Decl>, UtilityError>;

pub(super) fn invalid<T>(message: impl Into<String>) -> Result<T, UtilityError> {
    Err(UtilityError::InvalidValue(message.into()))
}

/// Inputs for one functional utility.
pub(crate) struct Request<'r, 'a> {
    pub(crate) emit: Emit,
    pub(crate) value: &'r ValueSpec<'a>,
    pub(crate) modifier: &'r Modifier<'a>,
    pub(crate) negative: bool,
    pub(crate) theme: &'r Theme,
}

impl Request<'_, '_> {
    /// Text of an arbitrary value or variable with `var()` references resolved.
    pub(super) fn raw(&self) -> Result<Option<Cow<'_, str>>, UtilityError> {
        let text = match self.value {
            ValueSpec::Arbitrary { value, .. } => value.as_ref(),
            ValueSpec::Variable { name, .. } => return variable(self.theme, name).map(Some),
            ValueSpec::None | ValueSpec::Named(_) => return Ok(None),
        };
        match self.theme.substitute(text) {
            Some(resolved) => Ok(Some(resolved)),
            None => invalid(format!("cannot resolve variables in `{text}`")),
        }
    }

    pub(super) fn hint(&self) -> Option<&str> {
        match self.value {
            ValueSpec::Arbitrary { hint, .. } | ValueSpec::Variable { hint, .. } => *hint,
            ValueSpec::None | ValueSpec::Named(_) => None,
        }
    }

    fn is_variable(&self) -> bool {
        matches!(self.value, ValueSpec::Variable { .. })
    }

    fn sign(&self, length: Length) -> Length {
        if self.negative {
            length.scale(-1.0)
        } else {
            length
        }
    }
}

/// The value of a variable shorthand `(--x)` or `(--x,fallback)`, which
/// Tailwind v4 reads as `var(--x,fallback)`.
pub(super) fn variable(theme: &Theme, name: &str) -> Result<Cow<'static, str>, UtilityError> {
    let call = format!("var({name})");
    if let Some(value) = theme.substitute(&call) {
        return Ok(Cow::Owned(value.into_owned()));
    }
    let variable = name.split_once(',').map_or(name, |(variable, _)| variable);
    match theme.var(variable.trim()) {
        None => invalid(format!("`{}` is not defined in the theme", variable.trim())),
        Some(_) => invalid(format!("cannot resolve variables in `{call}`")),
    }
}

/// Utilities that read a `/modifier`: opacity for colors, line height for
/// `text-*`, the color space for gradients, fractions for sizes. Others reject one, like Tailwind.
fn accepts_modifier(request: &Request<'_, '_>) -> bool {
    match request.emit {
        Emit::Background
        | Emit::Gradient(_)
        | Emit::GradientStop(_)
        | Emit::Text
        | Emit::Border(_)
        | Emit::Outline
        | Emit::DecorationColor => true,
        Emit::Width
        | Emit::Height
        | Emit::Size
        | Emit::MinWidth
        | Emit::MinHeight
        | Emit::MaxWidth
        | Emit::MaxHeight
        | Emit::Basis
        | Emit::Flex
        | Emit::Inset(_) => fraction(request).is_some(),
        Emit::Aspect => aspect_fraction(request).is_some(),
        _ => false,
    }
}

pub(crate) fn resolve(request: &Request<'_, '_>) -> Resolved {
    if !matches!(request.modifier, Modifier::None) && !accepts_modifier(request) {
        return invalid("this utility does not take a `/` modifier");
    }
    match request.emit {
        Emit::Padding(sides) => {
            let length = spacing(request)?;
            Ok(each_side(sides, |side| Decl::Padding(side, length)))
        }
        Emit::Margin(sides) => {
            let value = auto_or(request, |request| {
                spacing(request).map(|length| request.sign(length))
            })?;
            Ok(each_side(sides, |side| Decl::Margin(side, value)))
        }
        Emit::Inset(sides) => {
            let value = auto_or(request, |request| {
                spacing_fraction_full(request).map(|length| request.sign(length))
            })?;
            Ok(each_side(sides, |side| Decl::Inset(side, value)))
        }
        Emit::Gap => {
            let length = spacing(request)?;
            Ok(vec![Decl::RowGap(length), Decl::ColumnGap(length)])
        }
        Emit::GapX => Ok(vec![Decl::ColumnGap(spacing(request)?)]),
        Emit::GapY => Ok(vec![Decl::RowGap(spacing(request)?)]),
        Emit::Width => Ok(vec![Decl::Width(size(request, SizeKind::Normal)?)]),
        Emit::Height => Ok(vec![Decl::Height(size(request, SizeKind::Normal)?)]),
        Emit::Size => {
            let value = size(request, SizeKind::Normal)?;
            Ok(vec![Decl::Width(value), Decl::Height(value)])
        }
        Emit::MinWidth => Ok(vec![Decl::MinWidth(size(request, SizeKind::Normal)?)]),
        Emit::MinHeight => Ok(vec![Decl::MinHeight(size(request, SizeKind::Normal)?)]),
        Emit::MaxWidth => Ok(vec![Decl::MaxWidth(size(request, SizeKind::Max)?)]),
        Emit::MaxHeight => Ok(vec![Decl::MaxHeight(size(request, SizeKind::Max)?)]),
        Emit::Aspect => Ok(vec![Decl::AspectRatio(aspect_ratio(request)?)]),
        Emit::Basis => Ok(vec![Decl::FlexBasis(size(request, SizeKind::Normal)?)]),
        Emit::Background => match color(request)? {
            Some(value) => Ok(vec![Decl::BackgroundColor(value)]),
            None if matches!(request.value, ValueSpec::Named(_)) => invalid("not a theme color"),
            None => Err(UtilityError::Unsupported(
                "background images are not supported; use bg-linear-*, bg-radial-* or bg-conic-* for gradients".into(),
            )),
        },
        Emit::Gradient(kind) => gradient(request, kind),
        Emit::GradientAlias => gradient_alias(request),
        Emit::GradientStop(stop) => gradient_stop(request, stop),
        Emit::DecorationColor => match (color(request)?, request.value) {
            (Some(value), _) => Ok(vec![Decl::TextDecorationColor(value)]),
            (None, ValueSpec::Named(name)) if !name.starts_with(|c: char| c.is_ascii_digit()) => {
                invalid("not a theme color")
            }
            (None, _) => Err(UtilityError::Unsupported(
                "decoration thickness and style are not supported yet".into(),
            )),
        },
        Emit::Text => text(request),
        Emit::Border(sides) => border(request, sides),
        Emit::Outline => outline(request),
        Emit::OutlineOffset => {
            let offset = match request.value {
                ValueSpec::Named(name) => pixels(name),
                ValueSpec::None => None,
                _ => Some(arbitrary_length(request)?).filter(|offset| offset.percent == 0.0),
            };
            match offset {
                Some(offset) => Ok(vec![Decl::OutlineOffset(request.sign(offset))]),
                None => invalid("not an outline offset"),
            }
        }
        Emit::Font => font(request),
        Emit::FontStretch => Ok(vec![Decl::FontStretch(font_stretch(request)?)]),
        Emit::Leading => Ok(vec![Decl::LineHeight(leading(request)?)]),
        Emit::Tracking => {
            let length = tracking(request)?;
            Ok(vec![Decl::LetterSpacing(request.sign(length))])
        }
        Emit::Indent => Ok(vec![Decl::TextIndent(request.sign(spacing(request)?))]),
        Emit::Rounded(corners) => {
            let length = radius(request)?;
            Ok(corners
                .iter()
                .map(|corner: &Corner| Decl::Radius(*corner, length))
                .collect())
        }
        Emit::GridCols => Ok(vec![Decl::GridTemplateColumns(grid_template(request)?)]),
        Emit::GridRows => Ok(vec![Decl::GridTemplateRows(grid_template(request)?)]),
        Emit::ColSpan => {
            let (start, end) = span(request)?;
            Ok(vec![Decl::GridColumnStart(start), Decl::GridColumnEnd(end)])
        }
        Emit::RowSpan => {
            let (start, end) = span(request)?;
            Ok(vec![Decl::GridRowStart(start), Decl::GridRowEnd(end)])
        }
        Emit::ColStart => Ok(vec![Decl::GridColumnStart(grid_line(request)?)]),
        Emit::ColEnd => Ok(vec![Decl::GridColumnEnd(grid_line(request)?)]),
        Emit::RowStart => Ok(vec![Decl::GridRowStart(grid_line(request)?)]),
        Emit::RowEnd => Ok(vec![Decl::GridRowEnd(grid_line(request)?)]),
        Emit::Flex => {
            // `flex-1/2` is `flex: 50%`: grow and shrink 1 from a % basis.
            if let Some(basis) = fraction(request) {
                return Ok(vec![
                    Decl::FlexGrow(1.0),
                    Decl::FlexShrink(1.0),
                    Decl::FlexBasis(Size::Length(basis)),
                ]);
            }
            let grow = number(request)?;
            Ok(vec![
                Decl::FlexGrow(grow),
                Decl::FlexShrink(1.0),
                Decl::FlexBasis(Size::Length(Length::percent(0.0))),
            ])
        }
        Emit::Grow => Ok(vec![Decl::FlexGrow(number_or_one(request)?)]),
        Emit::Shrink => Ok(vec![Decl::FlexShrink(number_or_one(request)?)]),
        Emit::Order => Ok(vec![Decl::Order(signed_integer(request, "order")?)]),
        Emit::Opacity => Ok(vec![Decl::Opacity(percentage_fraction(request)?)]),
        Emit::Widows => Ok(vec![Decl::Widows(line_count(request)?)]),
        Emit::Orphans => Ok(vec![Decl::Orphans(line_count(request)?)]),
        Emit::LineClamp => match request.value {
            ValueSpec::Named("none") => Ok(vec![
                Decl::Overflow(Overflow::Visible),
                Decl::LineClamp(None),
            ]),
            _ => Ok(vec![
                Decl::Overflow(Overflow::Hidden),
                Decl::LineClamp(Some(line_count(request)?)),
            ]),
        },
    }
}

fn each_side<T>(sides: &[Side], decl: impl Fn(Side) -> T) -> Vec<T> {
    sides.iter().map(|side| decl(*side)).collect()
}

fn auto_or(
    request: &Request<'_, '_>,
    length: impl Fn(&Request<'_, '_>) -> Result<Length, UtilityError>,
) -> Result<LengthOrAuto, UtilityError> {
    if *request.value == ValueSpec::Named("auto") {
        return Ok(LengthOrAuto::Auto);
    }
    length(request).map(LengthOrAuto::Length)
}

/// An arbitrary value or variable as a length: arbitrary lengths, `calc()`,
/// unitless zero.
pub(super) fn arbitrary_length(request: &Request<'_, '_>) -> Result<Length, UtilityError> {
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
fn spacing(request: &Request<'_, '_>) -> Result<Length, UtilityError> {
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

fn spacing_multiplier(name: &str) -> Option<f32> {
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
pub(super) fn is_bare_number(text: &str) -> bool {
    let (integer, fraction) = match text.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (text, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    digits(integer)
        && (integer == "0" || !integer.starts_with('0'))
        && fraction.is_none_or(|fraction| digits(fraction) && !fraction.ends_with('0'))
}

/// [`is_bare_number`] for a named value; arbitrary values and variables pass.
fn is_bare_number_if_named(request: &Request<'_, '_>) -> bool {
    match request.value {
        ValueSpec::Named(name) => is_bare_number(name),
        _ => true,
    }
}

/// `w-1/2`: a fraction split by the modifier.
fn fraction(request: &Request<'_, '_>) -> Option<Length> {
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

fn spacing_fraction_full(request: &Request<'_, '_>) -> Result<Length, UtilityError> {
    if let Some(length) = fraction(request) {
        return Ok(length);
    }
    if *request.value == ValueSpec::Named("full") {
        return Ok(Length::percent(100.0));
    }
    spacing(request)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SizeKind {
    Normal,
    Max,
}

fn size(request: &Request<'_, '_>, kind: SizeKind) -> Result<Size, UtilityError> {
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
fn aspect_fraction(request: &Request<'_, '_>) -> Option<AspectRatio> {
    let (ValueSpec::Named(width), Modifier::Named(height)) = (request.value, request.modifier)
    else {
        return None;
    };
    spacing_multiplier(width)?;
    spacing_multiplier(height)?;
    parse_aspect_ratio(&format!("{width}/{height}"), request.theme.units())
}

fn aspect_ratio(request: &Request<'_, '_>) -> Result<AspectRatio, UtilityError> {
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

/// Color value, or `Ok(None)` when the value is not a color (for multi-type roots).
pub(super) fn color(request: &Request<'_, '_>) -> Result<Option<Color>, UtilityError> {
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
fn alpha_modifier(request: &Request<'_, '_>) -> Result<Option<f32>, UtilityError> {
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

fn text(request: &Request<'_, '_>) -> Resolved {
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

/// `2` in `border-2`: a whole number of CSS pixels.
fn pixels(name: &str) -> Option<Length> {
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
fn outline(request: &Request<'_, '_>) -> Resolved {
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

fn border(request: &Request<'_, '_>, sides: &'static [Side]) -> Resolved {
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

fn font(request: &Request<'_, '_>) -> Resolved {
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

fn leading(request: &Request<'_, '_>) -> Result<LineHeight, UtilityError> {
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
fn font_stretch(request: &Request<'_, '_>) -> Result<f32, UtilityError> {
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

fn tracking(request: &Request<'_, '_>) -> Result<Length, UtilityError> {
    match request.value {
        ValueSpec::Named(key) => request
            .theme
            .tracking(key)
            .map_or_else(|| invalid(format!("`{key}` is not a tracking value")), Ok),
        ValueSpec::None => invalid("a value is required"),
        _ => arbitrary_length(request),
    }
}

fn radius(request: &Request<'_, '_>) -> Result<Length, UtilityError> {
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

fn positive_integer(text: &str) -> Option<u32> {
    text.parse::<u32>().ok().filter(|value| *value > 0)
}

fn grid_template(request: &Request<'_, '_>) -> Result<GridTemplate, UtilityError> {
    match request.value {
        ValueSpec::Named("none") => Ok(GridTemplate::None),
        ValueSpec::Named("subgrid") => {
            Err(UtilityError::Unsupported("subgrid is not supported".into()))
        }
        ValueSpec::Named(count) => {
            let Some(count) = positive_integer(count)
                .filter(|count| (*count as usize) <= MAX_GRID_TRACKS)
                .filter(|_| is_bare_number(count))
            else {
                return invalid(format!("`{count}` is not a track count"));
            };
            let track = Track::MinMax(TrackBreadth::Length(Length::ZERO), TrackBreadth::Fr(1.0));
            Ok(GridTemplate::Tracks((0..count).map(|_| track).collect()))
        }
        ValueSpec::None => invalid("a value is required"),
        _ => {
            let raw = request.raw()?.unwrap_or_default();
            let tracks = parse_track_list(&raw, request.theme.units()).ok_or_else(|| {
                UtilityError::InvalidValue(format!("`{raw}` is not a track list"))
            })?;
            Ok(GridTemplate::Tracks(tracks.into()))
        }
    }
}

/// Parses a grid track list such as `30mm 1fr auto` or `repeat(3, minmax(0, 1fr))`;
/// `None` for invalid lists and lists over [`MAX_GRID_TRACKS`].
pub(crate) fn parse_track_list(text: &str, units: &UnitContext) -> Option<Vec<Track>> {
    let mut tracks = Vec::new();
    for part in split_whitespace_top_level(text) {
        if let Some(arguments) = function_arguments(part, "repeat") {
            let (count, inner) = arguments.split_once(',')?;
            let count = positive_integer(count.trim())?;
            let mut repeated = Vec::new();
            for track in split_whitespace_top_level(inner) {
                repeated.push(parse_track(track, units)?);
                if repeated.len() > MAX_GRID_TRACKS {
                    return None;
                }
            }
            if repeated.is_empty()
                || count as usize > MAX_GRID_TRACKS.saturating_sub(tracks.len()) / repeated.len()
            {
                return None;
            }
            for _ in 0..count {
                tracks.extend_from_slice(&repeated);
            }
            continue;
        }
        tracks.push(parse_track(part, units)?);
        if tracks.len() > MAX_GRID_TRACKS {
            return None;
        }
    }
    (!tracks.is_empty()).then_some(tracks)
}

fn parse_track(text: &str, units: &UnitContext) -> Option<Track> {
    if let Some(arguments) = function_arguments(text, "minmax") {
        let parts = split_top_level(arguments, ',');
        let [min, max] = parts.as_slice() else {
            return None;
        };
        return Some(Track::MinMax(
            parse_breadth(min.trim(), units)?,
            parse_breadth(max.trim(), units)?,
        ));
    }
    parse_breadth(text, units).map(Track::Breadth)
}

fn parse_breadth(text: &str, units: &UnitContext) -> Option<TrackBreadth> {
    match text {
        "auto" => return Some(TrackBreadth::Auto),
        "min-content" => return Some(TrackBreadth::MinContent),
        "max-content" => return Some(TrackBreadth::MaxContent),
        _ => {}
    }
    if let Some(dimension) = parse_dimension(text)
        && dimension.unit == Unit::Fr
    {
        return (dimension.value >= 0.0).then_some(TrackBreadth::Fr(dimension.value));
    }
    parse_length(text, units).map(TrackBreadth::Length)
}

fn span(request: &Request<'_, '_>) -> Result<(GridLine, GridLine), UtilityError> {
    if *request.value == ValueSpec::Named("full") {
        return Ok((GridLine::Line(1), GridLine::Line(-1)));
    }
    let count = integer(request)?;
    let count = u16::try_from(count)
        .ok()
        .filter(|count| *count > 0)
        .map_or_else(|| invalid("span must be a positive integer"), Ok)?;
    Ok((GridLine::Span(count), GridLine::Span(count)))
}

fn grid_line(request: &Request<'_, '_>) -> Result<GridLine, UtilityError> {
    if *request.value == ValueSpec::Named("auto") {
        return Ok(GridLine::Auto);
    }
    let line = signed_integer(request, "grid line")?;
    i16::try_from(line)
        .ok()
        .filter(|line| *line != 0)
        .map_or_else(
            || invalid("grid line out of range"),
            |line| Ok(GridLine::Line(line)),
        )
}

fn numeric_text<'a>(request: &'a Request<'_, '_>) -> Result<Cow<'a, str>, UtilityError> {
    match request.value {
        ValueSpec::Named(name) => Ok(Cow::Borrowed(name)),
        ValueSpec::None => invalid("a value is required"),
        _ => Ok(request.raw()?.unwrap_or_default()),
    }
}

fn integer(request: &Request<'_, '_>) -> Result<i32, UtilityError> {
    let text = numeric_text(request)?;
    text.trim()
        .parse::<i32>()
        .ok()
        .filter(|_| is_bare_number_if_named(request))
        .map_or_else(|| invalid(format!("`{text}` is not an integer")), Ok)
}

/// An integer negated by a `-` prefix; `-order-[-2147483648]` has no `i32`.
fn signed_integer(request: &Request<'_, '_>, what: &str) -> Result<i32, UtilityError> {
    let value = integer(request)?;
    if !request.negative {
        return Ok(value);
    }
    value
        .checked_neg()
        .map_or_else(|| invalid(format!("{what} out of range")), Ok)
}

fn number(request: &Request<'_, '_>) -> Result<f32, UtilityError> {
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

fn number_or_one(request: &Request<'_, '_>) -> Result<f32, UtilityError> {
    if *request.value == ValueSpec::None {
        return Ok(1.0);
    }
    number(request)
}

/// `opacity-50` = 0.5; arbitrary `[0.35]` or `[35%]`.
fn percentage_fraction(request: &Request<'_, '_>) -> Result<f32, UtilityError> {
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

fn line_count(request: &Request<'_, '_>) -> Result<u16, UtilityError> {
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
