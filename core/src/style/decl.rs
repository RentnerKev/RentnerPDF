//! Typed declarations: what one utility class or one typed `style` property
//! sets. Value types mirror CSS; lengths stay unresolved ([`Length`]).

use std::sync::Arc;

use super::align::{Align, Distribute};
use super::background::BackgroundDecl;
use super::between::BetweenDecl;
use super::color::Color;
use super::gradient::{GradientImage, GradientStop, StopColor};
use super::list::{ListStylePosition, ListStyleType};
use super::shadow::ShadowDecl;
use super::transform::TransformDecl;
use super::units::Length;
use crate::ir::{self, FontSynthesis, OverflowWrap, WordBreak};
use crate::text::{FontVariation, TextWrapMode, WhiteSpaceCollapse};

/// Inline base direction of a node (`rtl:`/`ltr:` variants, logical sides).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub(crate) enum Direction {
    #[default]
    Ltr,
    Rtl,
}

/// A box side; logical sides map to physical ones by [`Direction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Side {
    Top,
    Right,
    Bottom,
    Left,
    InlineStart,
    InlineEnd,
}

impl Side {
    pub(crate) const ALL: &'static [Self] = &[Self::Top, Self::Right, Self::Bottom, Self::Left];
    pub(crate) const X: &'static [Self] = &[Self::Left, Self::Right];
    pub(crate) const Y: &'static [Self] = &[Self::Top, Self::Bottom];

    pub(crate) fn physical(self, direction: Direction) -> Self {
        match (self, direction) {
            (Self::InlineStart, Direction::Ltr) | (Self::InlineEnd, Direction::Rtl) => Self::Left,
            (Self::InlineStart, Direction::Rtl) | (Self::InlineEnd, Direction::Ltr) => Self::Right,
            (side, _) => side,
        }
    }
}

/// A box corner; logical corners map to physical ones by [`Direction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Corner {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
    StartStart,
    StartEnd,
    EndEnd,
    EndStart,
}

impl Corner {
    pub(crate) const ALL: &'static [Self] = &[
        Self::TopLeft,
        Self::TopRight,
        Self::BottomRight,
        Self::BottomLeft,
    ];

    pub(crate) fn physical(self, direction: Direction) -> Self {
        let rtl = direction == Direction::Rtl;
        match self {
            Self::StartStart if rtl => Self::TopRight,
            Self::StartStart => Self::TopLeft,
            Self::StartEnd if rtl => Self::TopLeft,
            Self::StartEnd => Self::TopRight,
            Self::EndEnd if rtl => Self::BottomLeft,
            Self::EndEnd => Self::BottomRight,
            Self::EndStart if rtl => Self::BottomRight,
            Self::EndStart => Self::BottomLeft,
            physical => physical,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LengthOrAuto {
    Length(Length),
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Size {
    Length(Length),
    Auto,
    MinContent,
    MaxContent,
    FitContent,
    /// `max-w-none`.
    None,
}

/// `aspect-ratio`: the width of a border box over its height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum AspectRatio {
    /// An image keeps its own ratio, other boxes have none. Ratios without
    /// a meaning, such as `0/1`, mean the same.
    Auto,
    Ratio(f32),
    /// `auto 4/3`: an image keeps its own ratio, other boxes take this one.
    AutoOr(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Display {
    Block,
    Inline,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Position {
    Static,
    Relative,
    Absolute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
    Double,
    Hidden,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlexDirection {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FlexWrap {
    NoWrap,
    Wrap,
    WrapReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
    Start,
    End,
}

impl From<ir::TextAlign> for TextAlign {
    fn from(align: ir::TextAlign) -> Self {
        match align {
            ir::TextAlign::Left => Self::Left,
            ir::TextAlign::Center => Self::Center,
            ir::TextAlign::Right => Self::Right,
            ir::TextAlign::Justify => Self::Justify,
            ir::TextAlign::Start => Self::Start,
            ir::TextAlign::End => Self::End,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FontStyle {
    Normal,
    Italic,
}

/// CSS `font-stretch` keywords and their percentages (CSS Fonts 4, §2.3).
pub(crate) const FONT_STRETCH_KEYWORDS: [(&str, f32); 9] = [
    ("ultra-condensed", 50.0),
    ("extra-condensed", 62.5),
    ("condensed", 75.0),
    ("semi-condensed", 87.5),
    ("normal", 100.0),
    ("semi-expanded", 112.5),
    ("expanded", 125.0),
    ("extra-expanded", 150.0),
    ("ultra-expanded", 200.0),
];

/// A CSS `font-stretch` value: a keyword or a percentage from 50 % to 200 %.
pub(crate) fn parse_font_stretch(text: &str) -> Option<f32> {
    let text = text.trim();
    if let Some((_, percent)) = FONT_STRETCH_KEYWORDS
        .iter()
        .find(|(keyword, _)| keyword.eq_ignore_ascii_case(text))
    {
        return Some(*percent);
    }
    let percent: f32 = text.strip_suffix('%')?.trim().parse().ok()?;
    (50.0..=200.0).contains(&percent).then_some(percent)
}

/// A CSS `font-variation-settings` value: `normal`, or comma-separated
/// pairs of a quoted four-character axis tag and a number
/// (`"wght" 650, "GRAD" 50`). `None` when it is invalid.
pub(crate) fn parse_font_variation_settings(text: &str) -> Option<Arc<[FontVariation]>> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("normal") {
        return Some(Arc::from([]));
    }
    let mut settings: Vec<FontVariation> = Vec::new();
    for setting in text.split(',') {
        let setting = setting.trim();
        let quote = setting.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let rest = &setting[1..];
        let end = rest.find(quote)?;
        let value: f32 = rest[end + 1..].trim().parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        let variation = FontVariation::new(&rest[..end], value)?;
        // A later value for the same axis wins, as in CSS.
        settings.retain(|known| known.tag() != variation.tag());
        settings.push(variation);
    }
    Some(Arc::from(settings))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LineHeight {
    Normal,
    /// Unitless multiplier of the font size.
    Multiplier(f32),
    Length(Length),
}

/// `text-decoration-line`, in paint order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum TextDecorationLine {
    Underline,
    Overline,
    LineThrough,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TextDecorationStyle {
    Solid,
    Double,
    Dotted,
    Dashed,
    Wavy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextTransform {
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hyphens {
    None,
    Manual,
    Auto,
}

/// `text-wrap-style`: Tailwind's `text-balance` and `text-pretty`; the
/// `text-wrap` shorthand (`text-wrap`, `text-nowrap`) resets it to `auto`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextWrapStyle {
    Auto,
    Balance,
    Pretty,
}

/// One `font-variant-numeric` utility. Utilities of different groups
/// combine on an element (`tabular-nums slashed-zero`), as Tailwind's
/// `--tw-numeric-*` variables do; `normal-nums` resets them all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumericVariant {
    Normal,
    TabularNums,
    ProportionalNums,
    LiningNums,
    OldstyleNums,
    Ordinal,
    SlashedZero,
    DiagonalFractions,
    StackedFractions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Overflow {
    Visible,
    Hidden,
    Clip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextOverflow {
    Clip,
    Ellipsis,
}

/// `columns`: how many columns the content of a box flows in at most, and
/// how wide they are at least; neither for `auto`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Columns {
    pub(crate) count: Option<u16>,
    pub(crate) width: Option<Length>,
}

/// `break-before` / `break-after` (CSS Fragmentation 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BreakBetween {
    Auto,
    Avoid,
    AvoidPage,
    Page,
    Left,
    Right,
    Column,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BreakInside {
    Auto,
    Avoid,
    AvoidPage,
    AvoidColumn,
}

/// One grid track breadth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum TrackBreadth {
    Length(Length),
    Fr(f32),
    Auto,
    MinContent,
    MaxContent,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Track {
    Breadth(TrackBreadth),
    MinMax(TrackBreadth, TrackBreadth),
}

/// `grid-template-columns` / `grid-template-rows` with `repeat()` expanded.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum GridTemplate {
    None,
    Tracks(Arc<[Track]>),
}

/// A grid placement line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GridLine {
    Auto,
    Line(i16),
    Span(u16),
}

/// `vertical-align`; table cells use it to place their content in the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VerticalAlign {
    Baseline,
    Top,
    Middle,
    Bottom,
    TextTop,
    TextBottom,
    Sub,
    Super,
}

/// `object-fit` of an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ObjectFit {
    #[default]
    Fill,
    Contain,
    Cover,
    None,
    ScaleDown,
}

/// `object-position` as fractions of the free space on each axis: `0.0` is
/// the start (left, top), `0.5` the center, `1.0` the end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ObjectPosition {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

impl ObjectPosition {
    pub(crate) const CENTER: Self = Self { x: 0.5, y: 0.5 };
}

/// A typed declaration produced by one utility class.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Decl {
    Display(Display),
    Position(Position),
    Inset(Side, LengthOrAuto),
    Width(Size),
    Height(Size),
    MinWidth(Size),
    MinHeight(Size),
    MaxWidth(Size),
    MaxHeight(Size),
    AspectRatio(AspectRatio),
    Margin(Side, LengthOrAuto),
    Padding(Side, Length),
    BorderWidth(Side, Length),
    BorderColor(Side, Color),
    BorderStyle(BorderStyle),
    /// Margins and borders between the children of the node.
    Between(BetweenDecl),
    Radius(Corner, Length),
    OutlineWidth(Length),
    OutlineColor(Color),
    OutlineStyle(BorderStyle),
    OutlineOffset(Length),
    BackgroundColor(Color),
    /// `background-image`: a gradient, or `None` for `none`.
    BackgroundImage(Option<Arc<GradientImage>>),
    /// The color of `from-*`, `via-*` or `to-*`; `None` for `via-none`.
    GradientColor(GradientStop, Option<Box<StopColor>>),
    GradientPosition(GradientStop, Length),
    /// How the image of the node's `background` lies behind its box.
    Background(BackgroundDecl),
    Opacity(f32),
    /// `visibility`: `false` for `hidden`.
    Visible(bool),
    /// `translate`, `rotate`, `scale`, `transform` and `transform-origin`.
    Shadow(ShadowDecl),
    Transform(TransformDecl),
    FlexDirection(FlexDirection),
    FlexWrap(FlexWrap),
    FlexGrow(f32),
    FlexShrink(f32),
    FlexBasis(Size),
    AlignItems(Align),
    AlignSelf(Align),
    JustifyItems(Align),
    JustifySelf(Align),
    AlignContent(Distribute),
    JustifyContent(Distribute),
    RowGap(Length),
    ColumnGap(Length),
    GridTemplateColumns(GridTemplate),
    GridTemplateRows(GridTemplate),
    GridColumnStart(GridLine),
    GridColumnEnd(GridLine),
    GridRowStart(GridLine),
    GridRowEnd(GridLine),
    Order(i32),
    Color(Color),
    FontFamily(Arc<[Box<str>]>),
    FontSize(Length),
    FontWeight(u16),
    FontStyle(FontStyle),
    FontSynthesis(FontSynthesis),
    /// `font-stretch` as a percentage (50–200).
    FontStretch(f32),
    /// `font-variation-settings`; empty for `normal`.
    FontVariationSettings(Arc<[FontVariation]>),
    LineHeight(LineHeight),
    LetterSpacing(Length),
    TextIndent(Length),
    /// Emitted by every font-size utility (`text-sm`, `text-sm/6`, `text-[10pt]`).
    FontSizePairs(Box<FontSizePairs>),
    TextAlign(TextAlign),
    /// `None` for `none`.
    TextDecorationLine(Option<TextDecorationLine>),
    TextDecorationStyle(TextDecorationStyle),
    TextDecorationColor(Color),
    /// `auto` and `from-font` both take the thickness from the font.
    TextDecorationThickness(LengthOrAuto),
    TextUnderlineOffset(LengthOrAuto),
    TextTransform(TextTransform),
    /// `white-space` sets this and [`TextWrapMode`](Self::TextWrapMode).
    WhiteSpaceCollapse(WhiteSpaceCollapse),
    /// `text-wrap: wrap | nowrap` and `white-space`.
    TextWrapMode(TextWrapMode),
    OverflowWrap(OverflowWrap),
    WordBreak(WordBreak),
    Hyphens(Hyphens),
    TextWrapStyle(TextWrapStyle),
    NumericVariant(NumericVariant),
    Overflow(Overflow),
    TextOverflow(TextOverflow),
    /// `line-clamp`: the lines a text keeps; `None` for `none`.
    LineClamp(Option<u16>),
    Columns(Columns),
    ListStyleType(ListStyleType),
    ListStylePosition(ListStylePosition),
    BreakBefore(BreakBetween),
    BreakAfter(BreakBetween),
    BreakInside(BreakInside),
    Widows(u16),
    Orphans(u16),
    RepeatHeader(bool),
    /// `border-collapse: collapse`, or `separate` if `false`.
    BorderCollapse(bool),
    ObjectFit(ObjectFit),
    ObjectPosition(ObjectPosition),
    VerticalAlign(VerticalAlign),
}

impl Decl {
    /// Whether layout and paint show this declaration's effect today. The
    /// others are parsed and cascaded without a warning while their
    /// rendering is pending; the support matrix (`docs/tailwind-support.md`)
    /// lists them and explains the partial cases. Update this list together
    /// with the renderer.
    #[cfg(test)]
    pub(crate) fn is_rendered(&self) -> bool {
        match self {
            // Lays out as `pre-wrap`: preserved spaces still hang.
            Self::WhiteSpaceCollapse(WhiteSpaceCollapse::BreakSpaces)
            // Inline-level boxes are laid out at block level.
            | Self::Display(
                Display::Inline | Display::InlineBlock | Display::InlineFlex | Display::InlineGrid,
            )
            // Table cells align at the top for these.
            | Self::VerticalAlign(
                VerticalAlign::Baseline
                | VerticalAlign::TextTop
                | VerticalAlign::TextBottom
                | VerticalAlign::Sub
                | VerticalAlign::Super,
            ) => false,
            _ => true,
        }
    }
}

/// Line height, letter spacing and weight that come with a font-size utility.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct FontSizePairs {
    /// `text-sm/6`: set directly, like Tailwind's `line-height: calc(…)`.
    pub(crate) modifier_line_height: Option<LineHeight>,
    /// `--text-sm--line-height` and friends from the theme.
    pub(crate) line_height: Option<LineHeight>,
    pub(crate) letter_spacing: Option<Length>,
    pub(crate) font_weight: Option<u16>,
}
