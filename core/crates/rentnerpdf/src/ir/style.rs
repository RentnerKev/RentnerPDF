//! Typed `style` objects (D-08): CSS properties in camelCase that win over
//! `className` like inline styles. Lengths are points as numbers or CSS
//! lengths as strings (`"5mm"`, `"1rem"`, `"50%"`, `"calc(100% - 20mm)"`);
//! strings may use `var(--token)` from the theme. Invalid string values are
//! `INVALID_VALUE` warnings, like invalid classes.

use crate::decode::wire::{ReadError, ReadJson, Reader, wire_keyword, wire_struct};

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

impl ReadJson for StyleLength {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        Ok(match read_style_scalar(reader, "StyleLength")? {
            StyleScalar::Number(value) => Self::Points(value),
            StyleScalar::Css(value) => Self::Css(value),
        })
    }
}

impl ReadJson for LineHeight {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        Ok(match read_style_scalar(reader, "LineHeight")? {
            StyleScalar::Number(value) => Self::Multiplier(value),
            StyleScalar::Css(value) => Self::Css(value),
        })
    }
}

impl ReadJson for FontStretch {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        Ok(match read_style_scalar(reader, "FontStretch")? {
            StyleScalar::Number(value) => Self::Percent(value),
            StyleScalar::Css(value) => Self::Css(value),
        })
    }
}

enum StyleScalar {
    Number(f32),
    Css(String),
}

#[inline(never)]
fn read_style_scalar(reader: &mut Reader<'_>, name: &str) -> Result<StyleScalar, ReadError> {
    match reader.peek() {
        Some(b'"') => reader.read().map(StyleScalar::Css),
        Some(b'-' | b'0'..=b'9') => reader.read().map(StyleScalar::Number),
        _ => {
            reader.skip()?;
            Err(reader.error(format!(
                "data did not match any variant of untagged enum {name}"
            )))
        }
    }
}

/// Typed style properties of a page, view or text node.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(optional_fields, rename_all = "camelCase")
)]
pub struct Style {
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub display: Option<Display>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub width: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub height: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub min_width: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub min_height: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub max_width: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub max_height: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub padding: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub padding_top: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub padding_right: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub padding_bottom: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub padding_left: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub margin: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub margin_top: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub margin_right: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub margin_bottom: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub margin_left: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub flex_direction: Option<FlexDirection>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub flex_wrap: Option<FlexWrap>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub flex_grow: Option<f32>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub flex_shrink: Option<f32>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub flex_basis: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub align_items: Option<AlignItems>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub align_self: Option<AlignSelf>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub justify_content: Option<JustifyContent>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub gap: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub row_gap: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub column_gap: Option<StyleLength>,
    /// A CSS track list, for example `"30mm 1fr auto"` or `"repeat(3, 1fr)"`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub grid_template_columns: Option<String>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub grid_template_rows: Option<String>,
    /// A CSS color: hex, `rgb()`, `hsl()`, `oklch()`, `oklab()`,
    /// `color-mix()` or a basic named color.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub background_color: Option<String>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub border_width: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub border_color: Option<String>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub border_style: Option<BorderStyle>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub border_radius: Option<StyleLength>,
    /// 0 to 1.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub opacity: Option<f32>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub color: Option<String>,
    /// A CSS font family list, for example `"Inter, sans-serif"`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_family: Option<String>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_size: Option<StyleLength>,
    /// 1 to 1000; 400 is normal, 700 bold.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_weight: Option<u16>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_style: Option<FontStyle>,
    /// Which missing outline font faces may be synthesized. Inherits from
    /// the parent and defaults to `"none"`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_synthesis: Option<FontSynthesis>,
    /// Width of the face: condensed or expanded faces, the `wdth` axis of
    /// variable fonts.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_stretch: Option<FontStretch>,
    /// Axis positions of variable fonts as CSS `font-variation-settings`,
    /// for example `"'wght' 650, 'GRAD' 50"`, or `"normal"`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub font_variation_settings: Option<String>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub line_height: Option<LineHeight>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub letter_spacing: Option<StyleLength>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text_align: Option<TextAlign>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text_decoration: Option<TextDecoration>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text_transform: Option<TextTransform>,
    /// How spaces, tabs and line feeds collapse and whether lines wrap.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub white_space: Option<WhiteSpace>,
    /// Where lines may break within words.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub word_break: Option<WordBreak>,
    /// Whether a word may break to prevent overflow.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub overflow_wrap: Option<OverflowWrap>,
    /// Where words may be hyphenated; `auto` uses the patterns of the
    /// node's `lang`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub hyphens: Option<Hyphens>,
    /// How lines are chosen: `pretty` breaks the whole paragraph at once
    /// (Knuth–Plass), `balance` evens out the line lengths.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text_wrap_style: Option<TextWrapStyle>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub break_before: Option<BreakBetween>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub break_after: Option<BreakBetween>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub break_inside: Option<BreakInside>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub widows: Option<u16>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub orphans: Option<u16>,
    /// How an image fills its content box.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub object_fit: Option<ObjectFit>,
    /// Where an image sits in its content box when it does not fill it.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub object_position: Option<ObjectPosition>,
    /// Vertical alignment of a table cell's content (rows pass theirs to
    /// their cells); cells default to `middle`, as in HTML.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub vertical_align: Option<VerticalAlign>,
}

wire_struct!(Style {
    display: "display" => optional,
    width: "width" => optional,
    height: "height" => optional,
    min_width: "minWidth" => optional,
    min_height: "minHeight" => optional,
    max_width: "maxWidth" => optional,
    max_height: "maxHeight" => optional,
    padding: "padding" => optional,
    padding_top: "paddingTop" => optional,
    padding_right: "paddingRight" => optional,
    padding_bottom: "paddingBottom" => optional,
    padding_left: "paddingLeft" => optional,
    margin: "margin" => optional,
    margin_top: "marginTop" => optional,
    margin_right: "marginRight" => optional,
    margin_bottom: "marginBottom" => optional,
    margin_left: "marginLeft" => optional,
    flex_direction: "flexDirection" => optional,
    flex_wrap: "flexWrap" => optional,
    flex_grow: "flexGrow" => optional,
    flex_shrink: "flexShrink" => optional,
    flex_basis: "flexBasis" => optional,
    align_items: "alignItems" => optional,
    align_self: "alignSelf" => optional,
    justify_content: "justifyContent" => optional,
    gap: "gap" => optional,
    row_gap: "rowGap" => optional,
    column_gap: "columnGap" => optional,
    grid_template_columns: "gridTemplateColumns" => optional,
    grid_template_rows: "gridTemplateRows" => optional,
    background_color: "backgroundColor" => optional,
    border_width: "borderWidth" => optional,
    border_color: "borderColor" => optional,
    border_style: "borderStyle" => optional,
    border_radius: "borderRadius" => optional,
    opacity: "opacity" => optional,
    color: "color" => optional,
    font_family: "fontFamily" => optional,
    font_size: "fontSize" => optional,
    font_weight: "fontWeight" => optional,
    font_style: "fontStyle" => optional,
    font_synthesis: "fontSynthesis" => optional,
    font_stretch: "fontStretch" => optional,
    font_variation_settings: "fontVariationSettings" => optional,
    line_height: "lineHeight" => optional,
    letter_spacing: "letterSpacing" => optional,
    text_align: "textAlign" => optional,
    text_decoration: "textDecoration" => optional,
    text_transform: "textTransform" => optional,
    white_space: "whiteSpace" => optional,
    word_break: "wordBreak" => optional,
    overflow_wrap: "overflowWrap" => optional,
    hyphens: "hyphens" => optional,
    text_wrap_style: "textWrapStyle" => optional,
    break_before: "breakBefore" => optional,
    break_after: "breakAfter" => optional,
    break_inside: "breakInside" => optional,
    widows: "widows" => optional,
    orphans: "orphans" => optional,
    object_fit: "objectFit" => optional,
    object_position: "objectPosition" => optional,
    vertical_align: "verticalAlign" => optional,
});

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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum ObjectFit {
    Fill,
    Contain,
    Cover,
    None,
    ScaleDown,
}

wire_keyword!(ObjectFit {
    "fill" => Fill,
    "contain" => Contain,
    "cover" => Cover,
    "none" => None,
    "scale-down" => ScaleDown,
});

/// `object-position` keywords, as Tailwind's `object-*` position utilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum ObjectPosition {
    #[cfg_attr(feature = "typescript", ts(rename = "center"))]
    Center,
    #[cfg_attr(feature = "typescript", ts(rename = "top"))]
    Top,
    #[cfg_attr(feature = "typescript", ts(rename = "bottom"))]
    Bottom,
    #[cfg_attr(feature = "typescript", ts(rename = "left"))]
    Left,
    #[cfg_attr(feature = "typescript", ts(rename = "right"))]
    Right,
    #[cfg_attr(feature = "typescript", ts(rename = "top left"))]
    TopLeft,
    #[cfg_attr(feature = "typescript", ts(rename = "top right"))]
    TopRight,
    #[cfg_attr(feature = "typescript", ts(rename = "bottom left"))]
    BottomLeft,
    #[cfg_attr(feature = "typescript", ts(rename = "bottom right"))]
    BottomRight,
}

wire_keyword!(ObjectPosition {
    "center" => Center,
    "top" => Top,
    "bottom" => Bottom,
    "left" => Left,
    "right" => Right,
    "top left" => TopLeft,
    "top right" => TopRight,
    "bottom left" => BottomLeft,
    "bottom right" => BottomRight,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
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

wire_keyword!(Display {
    "block" => Block,
    "inline" => Inline,
    "inline-block" => InlineBlock,
    "flex" => Flex,
    "inline-flex" => InlineFlex,
    "grid" => Grid,
    "inline-grid" => InlineGrid,
    "none" => None,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum FlexDirection {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

wire_keyword!(FlexDirection {
    "row" => Row,
    "row-reverse" => RowReverse,
    "column" => Column,
    "column-reverse" => ColumnReverse,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum FlexWrap {
    Nowrap,
    Wrap,
    WrapReverse,
}

wire_keyword!(FlexWrap {
    "nowrap" => Nowrap,
    "wrap" => Wrap,
    "wrap-reverse" => WrapReverse,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum AlignItems {
    Start,
    End,
    FlexStart,
    FlexEnd,
    Center,
    Baseline,
    Stretch,
}

wire_keyword!(AlignItems {
    "start" => Start,
    "end" => End,
    "flex-start" => FlexStart,
    "flex-end" => FlexEnd,
    "center" => Center,
    "baseline" => Baseline,
    "stretch" => Stretch,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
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

wire_keyword!(AlignSelf {
    "auto" => Auto,
    "start" => Start,
    "end" => End,
    "flex-start" => FlexStart,
    "flex-end" => FlexEnd,
    "center" => Center,
    "baseline" => Baseline,
    "stretch" => Stretch,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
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

wire_keyword!(JustifyContent {
    "normal" => Normal,
    "start" => Start,
    "end" => End,
    "flex-start" => FlexStart,
    "flex-end" => FlexEnd,
    "center" => Center,
    "space-between" => SpaceBetween,
    "space-around" => SpaceAround,
    "space-evenly" => SpaceEvenly,
    "stretch" => Stretch,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
    Double,
    Hidden,
    None,
}

wire_keyword!(BorderStyle {
    "solid" => Solid,
    "dashed" => Dashed,
    "dotted" => Dotted,
    "double" => Double,
    "hidden" => Hidden,
    "none" => None,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum FontStyle {
    Normal,
    Italic,
}

wire_keyword!(FontStyle {
    "normal" => Normal,
    "italic" => Italic,
});

/// Synthetic bold and oblique allowed for missing faces.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "lowercase")
)]
pub enum FontSynthesis {
    #[default]
    None,
    Weight,
    Style,
    #[cfg_attr(feature = "typescript", ts(rename = "weight style"))]
    WeightStyle,
}

wire_keyword!(FontSynthesis {
    "none" => None,
    "weight" => Weight,
    "style" => Style,
    "weight style" => WeightStyle,
});

impl FontSynthesis {
    pub(crate) fn weight(self) -> bool {
        matches!(self, Self::Weight | Self::WeightStyle)
    }

    pub(crate) fn style(self) -> bool {
        matches!(self, Self::Style | Self::WeightStyle)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
    Start,
    End,
}

wire_keyword!(TextAlign {
    "left" => Left,
    "center" => Center,
    "right" => Right,
    "justify" => Justify,
    "start" => Start,
    "end" => End,
});

/// `vertical-align`. Table cells align their content at the top, middle or
/// bottom of the row; the other keywords align it like `baseline`, which
/// is the top for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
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

wire_keyword!(VerticalAlign {
    "baseline" => Baseline,
    "top" => Top,
    "middle" => Middle,
    "bottom" => Bottom,
    "text-top" => TextTop,
    "text-bottom" => TextBottom,
    "sub" => Sub,
    "super" => Super,
});

/// The line of `text-decoration` (`text-decoration-line`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum TextDecoration {
    None,
    Underline,
    Overline,
    LineThrough,
}

wire_keyword!(TextDecoration {
    "none" => None,
    "underline" => Underline,
    "overline" => Overline,
    "line-through" => LineThrough,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum TextTransform {
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

wire_keyword!(TextTransform {
    "none" => None,
    "uppercase" => Uppercase,
    "lowercase" => Lowercase,
    "capitalize" => Capitalize,
});

/// `white-space` controls how white space collapses and whether lines wrap.
/// RentnerPDF's initial value is `pre-line`: a line feed starts a new line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum WhiteSpace {
    Normal,
    #[cfg_attr(feature = "typescript", ts(rename = "nowrap"))]
    NoWrap,
    Pre,
    PreLine,
    PreWrap,
    BreakSpaces,
}

wire_keyword!(WhiteSpace {
    "normal" => Normal,
    "nowrap" => NoWrap,
    "pre" => Pre,
    "pre-line" => PreLine,
    "pre-wrap" => PreWrap,
    "break-spaces" => BreakSpaces,
});

/// `word-break` controls the ordinary break opportunities within words.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum WordBreak {
    #[default]
    Normal,
    BreakAll,
    KeepAll,
}

wire_keyword!(WordBreak {
    "normal" => Normal,
    "break-all" => BreakAll,
    "keep-all" => KeepAll,
});

/// `overflow-wrap` controls emergency breaks in words that would overflow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum OverflowWrap {
    #[default]
    Normal,
    BreakWord,
    Anywhere,
}

wire_keyword!(OverflowWrap {
    "normal" => Normal,
    "break-word" => BreakWord,
    "anywhere" => Anywhere,
});

/// `hyphens`: `manual` (the default) breaks only at soft hyphens (U+00AD),
/// `none` not even there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum Hyphens {
    None,
    Manual,
    Auto,
}

wire_keyword!(Hyphens {
    "none" => None,
    "manual" => Manual,
    "auto" => Auto,
});

/// `text-wrap-style`; `auto` (the default) breaks greedily.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum TextWrapStyle {
    Auto,
    Balance,
    Pretty,
}

wire_keyword!(TextWrapStyle {
    "auto" => Auto,
    "balance" => Balance,
    "pretty" => Pretty,
});

/// `break-before` / `break-after` (CSS Fragmentation 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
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

wire_keyword!(BreakBetween {
    "auto" => Auto,
    "avoid" => Avoid,
    "avoid-page" => AvoidPage,
    "page" => Page,
    "left" => Left,
    "right" => Right,
    "column" => Column,
    "all" => All,
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(rename_all = "kebab-case")
)]
pub enum BreakInside {
    Auto,
    Avoid,
    AvoidPage,
    AvoidColumn,
}

wire_keyword!(BreakInside {
    "auto" => Auto,
    "avoid" => Avoid,
    "avoid-page" => AvoidPage,
    "avoid-column" => AvoidColumn,
});
