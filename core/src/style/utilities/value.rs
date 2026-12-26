//! Value resolution for functional utilities.

mod border;
mod color;
mod columns;
mod grid;
mod length;
mod number;
mod text;

use std::borrow::Cow;

use super::gradient::{gradient, gradient_alias, gradient_stop};
use super::shadow::{ring, ring_offset, shadow};
use super::table::Emit;
use super::transform::{origin, rotate, scale, skew, translate};
use crate::style::between::BetweenDecl;
use crate::style::candidate::{Modifier, ValueSpec};
use crate::style::decl::{Corner, Decl, LengthOrAuto, Overflow, Side, Size};
use crate::style::theme::Theme;
use crate::style::units::Length;
pub(super) use border::pixels;
use border::{border, divide_width, outline, radius};
pub(super) use color::{alpha_modifier, color};
use columns::columns;
pub(crate) use grid::parse_track_list;
use grid::{grid_line, grid_template, span};
pub(crate) use length::parse_length;
use length::{SizeKind, aspect_fraction, aspect_ratio, fraction, size, spacing};
pub(super) use length::{arbitrary_length, is_bare_number, spacing_fraction_full};
pub(super) use number::whole_number;
use number::{line_count, number, number_or_one, percentage_fraction, signed_integer};
use text::{font, font_stretch, leading, text, tracking};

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

    pub(super) fn sign(&self, length: Length) -> Length {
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
        | Emit::Shadow(_)
        | Emit::Ring(_)
        | Emit::RingOffset
        | Emit::DivideColor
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
        | Emit::Inset(_)
        | Emit::Translate(_) => fraction(request).is_some(),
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
        Emit::Space(axis) => {
            let length = request.sign(spacing(request)?);
            Ok(vec![Decl::Between(BetweenDecl::Space(axis, length))])
        }
        Emit::DivideWidth(axis) => {
            let width = divide_width(request)?;
            Ok(vec![Decl::Between(BetweenDecl::DivideWidth(axis, width))])
        }
        Emit::DivideColor => match color(request)? {
            Some(color) => Ok(vec![Decl::Between(BetweenDecl::DivideColor(color))]),
            None => invalid("not a line style or a color"),
        },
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
        Emit::Shadow(side) => shadow(request, side),
        Emit::Ring(side) => ring(request, side),
        Emit::RingOffset => ring_offset(request),
        Emit::Rotate => rotate(request),
        Emit::Scale(axes) => scale(request, axes),
        Emit::Skew(axes) => skew(request, axes),
        Emit::Translate(axes) => translate(request, axes),
        Emit::TransformOrigin => origin(request),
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
        Emit::Columns => Ok(vec![Decl::Columns(columns(request)?)]),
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
