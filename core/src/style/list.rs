//! What `list-*` and `marker:*` set, and the marker of each list item.
//!
//! As with Tailwind's preflight, a list has no markers until a class or typed
//! style of its own sets some: the values of a list around it do not reach
//! its items. `marker:*` classes apply to the items of every list inside of
//! the box.

use std::fmt::Write as _;
use std::sync::Arc;

use super::color::Color;
use super::computed::ComputedStyle;
use super::decl::{Decl, FontStyle, LineHeight};
use super::document::TextStyleId;
use super::units::Length;
use crate::text::{FontVariation, NumericVariants};

/// The values of `list-style-type`, for messages.
pub(super) const LIST_STYLE_TYPES: &str = "`none`, `disc`, `circle`, `square`, `decimal`, `decimal-leading-zero`, `lower-alpha`, `upper-alpha`, `lower-roman`, `upper-roman` or a quoted string";

/// The bytes of a string that every item shows as its marker.
const MAX_STRING_BYTES: usize = 128;

/// `list-style-type`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum ListStyleType {
    #[default]
    None,
    Symbol(Symbol),
    Numbers(Numbering),
    /// The same text for every item, as it is.
    Text(Arc<str>),
}

/// The drawn markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Symbol {
    Disc,
    Circle,
    Square,
}

/// How the number of an item is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Numbering {
    Decimal,
    DecimalLeadingZero,
    LowerAlpha,
    UpperAlpha,
    LowerRoman,
    UpperRoman,
}

/// `list-style-position`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ListStylePosition {
    /// In front of the box of the item.
    #[default]
    Outside,
    /// At the start of the first line of the item.
    Inside,
}

impl ListStyleType {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if let Some(quote) = text.chars().next().filter(|c| matches!(c, '"' | '\'')) {
            let inner = text.get(1..)?.strip_suffix(quote)?;
            let is_plain = !inner.contains(quote) && !inner.chars().any(char::is_control);
            return (is_plain && inner.len() <= MAX_STRING_BYTES)
                .then(|| Self::Text(Arc::from(inner)));
        }
        Some(match text.to_ascii_lowercase().as_str() {
            "none" => Self::None,
            "disc" => Self::Symbol(Symbol::Disc),
            "circle" => Self::Symbol(Symbol::Circle),
            "square" => Self::Symbol(Symbol::Square),
            "decimal" => Self::Numbers(Numbering::Decimal),
            "decimal-leading-zero" => Self::Numbers(Numbering::DecimalLeadingZero),
            "lower-alpha" | "lower-latin" => Self::Numbers(Numbering::LowerAlpha),
            "upper-alpha" | "upper-latin" => Self::Numbers(Numbering::UpperAlpha),
            "lower-roman" => Self::Numbers(Numbering::LowerRoman),
            "upper-roman" => Self::Numbers(Numbering::UpperRoman),
            _ => return None,
        })
    }

    /// The marker of the item with the number `ordinal`.
    pub(crate) fn content(&self, ordinal: i64) -> Option<MarkerContent> {
        Some(match self {
            Self::None => return None,
            // As in CSS, an item with an empty string has no marker.
            Self::Text(text) if text.is_empty() => return None,
            Self::Symbol(symbol) => MarkerContent::Symbol(*symbol),
            Self::Numbers(numbering) => MarkerContent::Text(numbering.marker(ordinal).into()),
            Self::Text(text) => MarkerContent::Text(Arc::clone(text)),
        })
    }
}

impl Symbol {
    /// The character that a screen reader gets for the drawn symbol.
    pub(crate) const fn character(self) -> &'static str {
        match self {
            Self::Disc => "\u{2022}",
            Self::Circle => "\u{25e6}",
            Self::Square => "\u{25aa}",
        }
    }
}

impl Numbering {
    /// The number with its full stop and the space before the content.
    fn marker(self, ordinal: i64) -> String {
        let letters = |first| alphabetic(ordinal, first);
        let mut marker = match self {
            Self::Decimal => None,
            // The sign counts as one of the two places, as in CSS.
            Self::DecimalLeadingZero => Some(format!("{ordinal:02}")),
            Self::LowerAlpha => letters(b'a'),
            Self::UpperAlpha => letters(b'A'),
            Self::LowerRoman => roman(ordinal),
            Self::UpperRoman => roman(ordinal).map(|roman| roman.to_ascii_uppercase()),
        }
        // Numbers that a system cannot write are decimal, as in CSS.
        .unwrap_or_else(|| ordinal.to_string());
        marker.push_str(". ");
        marker
    }
}

/// `a` to `z`, then `aa`, `ab` and so on.
fn alphabetic(ordinal: i64, first: u8) -> Option<String> {
    let mut rest = u64::try_from(ordinal).ok().filter(|rest| *rest > 0)?;
    let mut letters = Vec::new();
    while rest > 0 {
        rest -= 1;
        letters.push(char::from(first + (rest % 26) as u8));
        rest /= 26;
    }
    Some(letters.iter().rev().collect())
}

fn roman(ordinal: i64) -> Option<String> {
    const DIGITS: [(i64, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    if !(1..=3999).contains(&ordinal) {
        return None;
    }
    let mut rest = ordinal;
    let mut roman = String::new();
    for (value, digits) in DIGITS {
        while rest >= value {
            let _ = roman.write_str(digits);
            rest -= value;
        }
    }
    Some(roman)
}

/// The specified `list-*` and `marker:*` of one node.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ListStyle {
    pub(super) kind: Option<ListStyleType>,
    pub(super) position: Option<ListStylePosition>,
    pub(super) marker: Option<MarkerStyle>,
}

/// What `marker:*` classes set: the properties that CSS allows on a marker.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct MarkerStyle {
    color: Option<Color>,
    font_family: Option<Arc<[Box<str>]>>,
    font_size: Option<Length>,
    line_height: Option<LineHeight>,
    font_weight: Option<u16>,
    font_style: Option<FontStyle>,
    font_stretch: Option<f32>,
    font_variation_settings: Option<Arc<[FontVariation]>>,
    numeric: Option<NumericVariants>,
}

impl MarkerStyle {
    /// Whether a marker takes `decl`.
    pub(super) fn takes(decl: &Decl) -> bool {
        matches!(
            decl,
            Decl::Color(_)
                | Decl::FontFamily(_)
                | Decl::FontSize(_)
                | Decl::LineHeight(_)
                | Decl::FontWeight(_)
                | Decl::FontStyle(_)
                | Decl::FontStretch(_)
                | Decl::FontVariationSettings(_)
                | Decl::NumericVariant(_)
        )
    }

    /// The properties for markers in the cascaded `style`.
    pub(super) fn of(style: ComputedStyle) -> Self {
        Self {
            color: style.color,
            font_family: style.font_family,
            font_size: style.font_size,
            line_height: style.line_height,
            font_weight: style.font_weight,
            font_style: style.font_style,
            font_stretch: style.font_stretch,
            font_variation_settings: style.font_variation_settings,
            numeric: style.numeric,
        }
    }

    /// These properties, and those of `outer` that this style leaves open.
    fn over(self, outer: Self) -> Self {
        Self {
            color: self.color.or(outer.color),
            font_family: self.font_family.or(outer.font_family),
            font_size: self.font_size.or(outer.font_size),
            line_height: self.line_height.or(outer.line_height),
            font_weight: self.font_weight.or(outer.font_weight),
            font_style: self.font_style.or(outer.font_style),
            font_stretch: self.font_stretch.or(outer.font_stretch),
            font_variation_settings: self
                .font_variation_settings
                .or(outer.font_variation_settings),
            numeric: self.numeric.or(outer.numeric),
        }
    }

    /// The style of a text with these properties.
    pub(super) fn text(&self) -> ComputedStyle {
        ComputedStyle {
            sets_inherited: true,
            color: self.color,
            font_family: self.font_family.clone(),
            font_size: self.font_size,
            line_height: self.line_height,
            font_weight: self.font_weight,
            font_style: self.font_style,
            font_stretch: self.font_stretch,
            font_variation_settings: self.font_variation_settings.clone(),
            numeric: self.numeric,
            ..ComputedStyle::default()
        }
    }
}

/// The values that items take from the boxes around them.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct InheritedList {
    pub(super) kind: ListStyleType,
    pub(super) position: ListStylePosition,
    pub(super) marker: Option<MarkerStyle>,
}

impl InheritedList {
    /// The values of a node with the style `own` below one with `outer`.
    pub(super) fn child(outer: Option<&Self>, own: &ListStyle) -> Self {
        let outer = outer.cloned().unwrap_or_default();
        Self {
            kind: own.kind.clone().unwrap_or(outer.kind),
            position: own.position.unwrap_or(outer.position),
            marker: match (own.marker.clone(), outer.marker) {
                (Some(own), Some(outer)) => Some(own.over(outer)),
                (own, outer) => own.or(outer),
            },
        }
    }
}

/// The marker of a list item.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ListMarker {
    pub(crate) content: MarkerContent,
    pub(crate) position: ListStylePosition,
    /// What the content was written with.
    pub(crate) kind: ListStyleType,
    /// The style of the text, whose color and font size a symbol takes.
    pub(crate) text: TextStyleId,
}

/// What a marker shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MarkerContent {
    Symbol(Symbol),
    Text(Arc<str>),
}

#[cfg(test)]
#[allow(clippy::expect_used, reason = "test code asserts invariants")]
mod tests {
    use super::*;

    fn marker(kind: &str, ordinal: i64) -> String {
        let kind = ListStyleType::parse(kind).expect("a type of CSS");
        match kind.content(ordinal) {
            Some(MarkerContent::Text(text)) => text.to_string(),
            Some(MarkerContent::Symbol(symbol)) => symbol.character().into(),
            None => "no marker".into(),
        }
    }

    #[test]
    fn numbers_are_written_as_in_css() {
        for (kind, ordinal, expected) in [
            ("decimal", 1, "1. "),
            ("decimal", -3, "-3. "),
            ("decimal-leading-zero", 7, "07. "),
            ("decimal-leading-zero", 107, "107. "),
            ("decimal-leading-zero", -7, "-7. "),
            ("lower-alpha", 1, "a. "),
            ("lower-latin", 26, "z. "),
            ("lower-alpha", 27, "aa. "),
            ("upper-alpha", 28, "AB. "),
            ("upper-latin", 703, "AAA. "),
            ("lower-alpha", 0, "0. "),
            ("lower-alpha", -1, "-1. "),
            ("lower-roman", 1994, "mcmxciv. "),
            ("upper-roman", 3999, "MMMCMXCIX. "),
            ("upper-roman", 4000, "4000. "),
            ("lower-roman", 0, "0. "),
            ("decimal", i64::MIN, "-9223372036854775808. "),
            ("lower-alpha", i64::MAX, "crpxnlskvljfhg. "),
        ] {
            assert_eq!(marker(kind, ordinal), expected, "{kind} {ordinal}");
        }
    }

    #[test]
    fn strings_are_shown_as_they_are() {
        assert_eq!(marker("\"– \"", 4), "– ");
        assert_eq!(marker(" '→' ", 4), "→");
        assert_eq!(marker("''", 4), "no marker");
        assert_eq!(marker("none", 4), "no marker");
        assert_eq!(marker("DISC", 4), "•");
        for invalid in [
            "",
            "\"",
            "'a",
            "'a'b'",
            "disc circle",
            "'a\nb'",
            "lower-greek",
        ] {
            assert_eq!(ListStyleType::parse(invalid), None, "{invalid}");
        }
        let long = format!("'{}'", "x".repeat(MAX_STRING_BYTES + 1));
        assert_eq!(ListStyleType::parse(&long), None);
    }
}
