//! Typed `style` objects (D-08): CSS properties in camelCase that win over
//! `className` like inline styles. Lengths are points as numbers or CSS
//! lengths as strings (`"5mm"`, `"1rem"`, `"50%"`, `"calc(100% - 20mm)"`);
//! strings may use `var(--token)` from the theme. Invalid string values are
//! `INVALID_VALUE` warnings, like invalid classes.

use std::fmt;

use serde::de::{Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

/// A length: points as a number, or a CSS length as a string. Margins also
/// take `"auto"`; sizes take `"auto"`, `"min-content"`, `"max-content"`,
/// `"fit-content"` and, for maximum sizes, `"none"`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(untagged))]
pub enum StyleLength {
    Points(f32),
    Css(String),
}

/// A line height: a number multiplies the font size (as in CSS); a string is
/// a CSS length or `"normal"`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(untagged))]
pub enum LineHeight {
    Multiplier(f32),
    Css(String),
}

/// A `font-stretch`: a number is a percentage (`75`); a string is a CSS
/// keyword (`"condensed"`) or percentage (`"75%"`), 50 % to 200 %.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(untagged))]
pub enum FontStretch {
    Percent(f32),
    Css(String),
}

impl<'de> Deserialize<'de> for StyleLength {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match read_style_scalar(deserializer, "StyleLength")? {
            StyleScalar::Number(value) => Self::Points(value),
            StyleScalar::Css(value) => Self::Css(value),
        })
    }
}

impl<'de> Deserialize<'de> for LineHeight {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match read_style_scalar(deserializer, "LineHeight")? {
            StyleScalar::Number(value) => Self::Multiplier(value),
            StyleScalar::Css(value) => Self::Css(value),
        })
    }
}

impl<'de> Deserialize<'de> for FontStretch {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match read_style_scalar(deserializer, "FontStretch")? {
            StyleScalar::Number(value) => Self::Percent(value),
            StyleScalar::Css(value) => Self::Css(value),
        })
    }
}

enum StyleScalar {
    Number(f32),
    Css(String),
}

/// Share the scalar decoding and error paths across the three style types.
#[inline(never)]
fn read_style_scalar<'de, D: Deserializer<'de>>(
    deserializer: D,
    name: &'static str,
) -> Result<StyleScalar, D::Error> {
    deserializer.deserialize_any(StyleValue(name))
}

struct StyleValue(&'static str);

impl StyleValue {
    fn invalid<E: Error>(&self) -> E {
        E::custom(format_args!(
            "data did not match any variant of untagged enum {}",
            self.0
        ))
    }
}

impl<'de> Visitor<'de> for StyleValue {
    type Value = StyleScalar;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a number or a string")
    }

    fn visit_f32<E: Error>(self, value: f32) -> Result<Self::Value, E> {
        Ok(StyleScalar::Number(value))
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<Self::Value, E> {
        self.visit_f32(value as f32)
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<Self::Value, E> {
        self.visit_f32(value as f32)
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<Self::Value, E> {
        self.visit_f32(value as f32)
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<Self::Value, E> {
        self.visit_string(value.to_owned())
    }

    fn visit_string<E: Error>(self, value: String) -> Result<Self::Value, E> {
        Ok(StyleScalar::Css(value))
    }

    fn visit_char<E: Error>(self, _: char) -> Result<Self::Value, E> {
        Err(self.invalid())
    }

    fn visit_bytes<E: Error>(self, value: &[u8]) -> Result<Self::Value, E> {
        let value = std::str::from_utf8(value).map_err(|_| self.invalid())?;
        self.visit_str(value)
    }

    fn visit_byte_buf<E: Error>(self, value: Vec<u8>) -> Result<Self::Value, E> {
        let value = String::from_utf8(value).map_err(|_| self.invalid())?;
        self.visit_string(value)
    }

    fn visit_bool<E: Error>(self, _: bool) -> Result<Self::Value, E> {
        Err(self.invalid())
    }

    fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
        Err(self.invalid())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut values: A) -> Result<Self::Value, A::Error> {
        // Keep malformed-value errors and the position after a valid array.
        while values.next_element::<IgnoredAny>()?.is_some() {}
        Err(self.invalid())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut values: A) -> Result<Self::Value, A::Error> {
        while values.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Err(self.invalid())
    }
}

/// Typed style properties of a page, view or text node.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Style {
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub display: Option<Display>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub width: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub height: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub min_width: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub min_height: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub max_width: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub max_height: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub padding: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub padding_top: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub padding_right: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub padding_bottom: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub padding_left: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub margin: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub margin_top: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub margin_right: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub margin_bottom: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub margin_left: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub flex_direction: Option<FlexDirection>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub flex_wrap: Option<FlexWrap>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub flex_grow: Option<f32>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub flex_shrink: Option<f32>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub flex_basis: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub align_items: Option<AlignItems>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub align_self: Option<AlignSelf>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub justify_content: Option<JustifyContent>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub gap: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub row_gap: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub column_gap: Option<StyleLength>,
    /// A CSS track list, for example `"30mm 1fr auto"` or `"repeat(3, 1fr)"`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub grid_template_columns: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub grid_template_rows: Option<String>,
    /// A CSS color: hex, `rgb()`, `hsl()`, `oklch()`, `oklab()`,
    /// `color-mix()` or a basic named color.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub background_color: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub border_width: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub border_color: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub border_style: Option<BorderStyle>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub border_radius: Option<StyleLength>,
    /// 0 to 1.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub opacity: Option<f32>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub color: Option<String>,
    /// A CSS font family list, for example `"Inter, sans-serif"`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_family: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_size: Option<StyleLength>,
    /// 1 to 1000; 400 is normal, 700 bold.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_weight: Option<u16>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_style: Option<FontStyle>,
    /// Which missing outline font faces may be synthesized. Inherits from
    /// the parent and defaults to `"none"`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_synthesis: Option<FontSynthesis>,
    /// Width of the face: condensed or expanded faces, the `wdth` axis of
    /// variable fonts.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_stretch: Option<FontStretch>,
    /// Axis positions of variable fonts as CSS `font-variation-settings`,
    /// for example `"'wght' 650, 'GRAD' 50"`, or `"normal"`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_variation_settings: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub line_height: Option<LineHeight>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub letter_spacing: Option<StyleLength>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text_align: Option<TextAlign>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text_decoration: Option<TextDecoration>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text_transform: Option<TextTransform>,
    /// Where words may be hyphenated; `auto` uses the patterns of the
    /// node's `lang`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub hyphens: Option<Hyphens>,
    /// How lines are chosen: `pretty` breaks the whole paragraph at once
    /// (Knuth–Plass), `balance` evens out the line lengths.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text_wrap_style: Option<TextWrapStyle>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub break_before: Option<BreakBetween>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub break_after: Option<BreakBetween>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub break_inside: Option<BreakInside>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub widows: Option<u16>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub orphans: Option<u16>,
    /// How an image fills its content box.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub object_fit: Option<ObjectFit>,
    /// Where an image sits in its content box when it does not fill it.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub object_position: Option<ObjectPosition>,
    /// Vertical alignment of a table cell's content (rows pass theirs to
    /// their cells); cells default to `middle`, as in HTML.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub vertical_align: Option<VerticalAlign>,
}

impl Style {
    /// All CSS strings accepted by the inline style parser.
    pub(crate) fn css_values(&self) -> impl Iterator<Item = &str> {
        let lengths = [
            &self.width,
            &self.height,
            &self.min_width,
            &self.min_height,
            &self.max_width,
            &self.max_height,
            &self.padding,
            &self.padding_top,
            &self.padding_right,
            &self.padding_bottom,
            &self.padding_left,
            &self.margin,
            &self.margin_top,
            &self.margin_right,
            &self.margin_bottom,
            &self.margin_left,
            &self.flex_basis,
            &self.gap,
            &self.row_gap,
            &self.column_gap,
            &self.border_width,
            &self.border_radius,
            &self.font_size,
            &self.letter_spacing,
        ]
        .into_iter()
        .filter_map(|value| match value {
            Some(StyleLength::Css(css)) => Some(css.as_str()),
            _ => None,
        });
        let strings = [
            self.grid_template_columns.as_deref(),
            self.grid_template_rows.as_deref(),
            self.background_color.as_deref(),
            self.border_color.as_deref(),
            self.color.as_deref(),
            self.font_family.as_deref(),
            self.font_variation_settings.as_deref(),
            match &self.line_height {
                Some(LineHeight::Css(css)) => Some(css.as_str()),
                _ => None,
            },
            match &self.font_stretch {
                Some(FontStretch::Css(css)) => Some(css.as_str()),
                _ => None,
            },
        ];
        lengths.chain(strings.into_iter().flatten())
    }
}

/// `object-fit` of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum ObjectFit {
    Fill,
    Contain,
    Cover,
    None,
    ScaleDown,
}

/// `object-position` keywords, as Tailwind's `object-*` position utilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ObjectPosition {
    #[serde(rename = "center")]
    Center,
    #[serde(rename = "top")]
    Top,
    #[serde(rename = "bottom")]
    Bottom,
    #[serde(rename = "left")]
    Left,
    #[serde(rename = "right")]
    Right,
    #[serde(rename = "top left")]
    TopLeft,
    #[serde(rename = "top right")]
    TopRight,
    #[serde(rename = "bottom left")]
    BottomLeft,
    #[serde(rename = "bottom right")]
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum Display {
    Block,
    Inline,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum FlexDirection {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum FlexWrap {
    Nowrap,
    Wrap,
    WrapReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum AlignItems {
    Start,
    End,
    FlexStart,
    FlexEnd,
    Center,
    Baseline,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum AlignSelf {
    Auto,
    Start,
    End,
    FlexStart,
    FlexEnd,
    Center,
    Baseline,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum JustifyContent {
    Normal,
    Start,
    End,
    FlexStart,
    FlexEnd,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
    Double,
    Hidden,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum FontStyle {
    Normal,
    Italic,
}

/// Synthetic bold and oblique allowed for missing faces.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum FontSynthesis {
    #[default]
    None,
    Weight,
    Style,
    #[serde(rename = "weight style")]
    WeightStyle,
}

impl FontSynthesis {
    pub(crate) fn weight(self) -> bool {
        matches!(self, Self::Weight | Self::WeightStyle)
    }

    pub(crate) fn style(self) -> bool {
        matches!(self, Self::Style | Self::WeightStyle)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
    Start,
    End,
}

/// `vertical-align`. Table cells align their content at the top, middle or
/// bottom of the row; the other keywords align it like `baseline`, which
/// is the top for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum VerticalAlign {
    Baseline,
    Top,
    Middle,
    Bottom,
    TextTop,
    TextBottom,
    Sub,
    Super,
}

/// The line of `text-decoration` (`text-decoration-line`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum TextDecoration {
    None,
    Underline,
    Overline,
    LineThrough,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum TextTransform {
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

/// `hyphens`: `manual` (the default) breaks only at soft hyphens (U+00AD),
/// `none` not even there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum Hyphens {
    None,
    Manual,
    Auto,
}

/// `text-wrap-style`; `auto` (the default) breaks greedily.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum TextWrapStyle {
    Auto,
    Balance,
    Pretty,
}

/// `break-before` / `break-after` (CSS Fragmentation 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum BreakBetween {
    Auto,
    Avoid,
    AvoidPage,
    Page,
    Left,
    Right,
    Column,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum BreakInside {
    Auto,
    Avoid,
    AvoidPage,
    AvoidColumn,
}
