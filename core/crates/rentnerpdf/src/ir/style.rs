//! Typed `style` objects (D-08): CSS properties in camelCase that win over
//! `className` like inline styles. Lengths are points as numbers or CSS
//! lengths as strings (`"5mm"`, `"1rem"`, `"50%"`, `"calc(100% - 20mm)"`);
//! strings may use `var(--token)` from the theme. Invalid string values are
//! `INVALID_VALUE` warnings, like invalid classes.

use serde::Deserialize;

/// A length: points as a number, or a CSS length as a string. Margins also
/// take `"auto"`; sizes take `"auto"`, `"min-content"`, `"max-content"`,
/// `"fit-content"` and, for maximum sizes, `"none"`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(untagged)]
pub enum StyleLength {
    Points(f32),
    Css(String),
}

/// A line height: a number multiplies the font size (as in CSS); a string is
/// a CSS length or `"normal"`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(untagged)]
pub enum LineHeight {
    Multiplier(f32),
    Css(String),
}

/// A `font-stretch`: a number is a percentage (`75`); a string is a CSS
/// keyword (`"condensed"`) or percentage (`"75%"`), 50 % to 200 %.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(untagged)]
pub enum FontStretch {
    Percent(f32),
    Css(String),
}

/// Typed style properties of a page, view or text node.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Style {
    pub display: Option<Display>,
    pub width: Option<StyleLength>,
    pub height: Option<StyleLength>,
    pub min_width: Option<StyleLength>,
    pub min_height: Option<StyleLength>,
    pub max_width: Option<StyleLength>,
    pub max_height: Option<StyleLength>,
    pub padding: Option<StyleLength>,
    pub padding_top: Option<StyleLength>,
    pub padding_right: Option<StyleLength>,
    pub padding_bottom: Option<StyleLength>,
    pub padding_left: Option<StyleLength>,
    pub margin: Option<StyleLength>,
    pub margin_top: Option<StyleLength>,
    pub margin_right: Option<StyleLength>,
    pub margin_bottom: Option<StyleLength>,
    pub margin_left: Option<StyleLength>,
    pub flex_direction: Option<FlexDirection>,
    pub flex_wrap: Option<FlexWrap>,
    pub flex_grow: Option<f32>,
    pub flex_shrink: Option<f32>,
    pub flex_basis: Option<StyleLength>,
    pub align_items: Option<AlignItems>,
    pub align_self: Option<AlignSelf>,
    pub justify_content: Option<JustifyContent>,
    pub gap: Option<StyleLength>,
    pub row_gap: Option<StyleLength>,
    pub column_gap: Option<StyleLength>,
    /// A CSS track list, for example `"30mm 1fr auto"` or `"repeat(3, 1fr)"`.
    pub grid_template_columns: Option<String>,
    pub grid_template_rows: Option<String>,
    /// A CSS color: hex, `rgb()`, `hsl()`, `oklch()`, `oklab()`,
    /// `color-mix()` or a basic named color.
    pub background_color: Option<String>,
    pub border_width: Option<StyleLength>,
    pub border_color: Option<String>,
    pub border_style: Option<BorderStyle>,
    pub border_radius: Option<StyleLength>,
    /// 0 to 1.
    pub opacity: Option<f32>,
    pub color: Option<String>,
    /// A CSS font family list, for example `"Inter, sans-serif"`.
    pub font_family: Option<String>,
    pub font_size: Option<StyleLength>,
    /// 1 to 1000; 400 is normal, 700 bold.
    pub font_weight: Option<u16>,
    pub font_style: Option<FontStyle>,
    /// Width of the face: condensed or expanded faces, the `wdth` axis of
    /// variable fonts.
    pub font_stretch: Option<FontStretch>,
    /// Axis positions of variable fonts as CSS `font-variation-settings`,
    /// for example `"'wght' 650, 'GRAD' 50"`, or `"normal"`.
    pub font_variation_settings: Option<String>,
    pub line_height: Option<LineHeight>,
    pub letter_spacing: Option<StyleLength>,
    pub text_align: Option<TextAlign>,
    pub text_decoration: Option<TextDecoration>,
    pub text_transform: Option<TextTransform>,
    /// Where words may be hyphenated; `auto` uses the patterns of the
    /// node's `lang`.
    pub hyphens: Option<Hyphens>,
    /// How lines are chosen: `pretty` breaks the whole paragraph at once
    /// (Knuth–Plass), `balance` evens out the line lengths.
    pub text_wrap_style: Option<TextWrapStyle>,
    pub break_before: Option<BreakBetween>,
    pub break_after: Option<BreakBetween>,
    pub break_inside: Option<BreakInside>,
    pub widows: Option<u16>,
    pub orphans: Option<u16>,
    /// How an image fills its content box.
    pub object_fit: Option<ObjectFit>,
    /// Where an image sits in its content box when it does not fill it.
    pub object_position: Option<ObjectPosition>,
    /// Vertical alignment of a table cell's content (rows pass theirs to
    /// their cells); cells default to `middle`, as in HTML.
    pub vertical_align: Option<VerticalAlign>,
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
