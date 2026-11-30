//! Typed declarations and the computed style struct they produce.

use std::sync::Arc;

use crate::color::Color;
use crate::units::Length;

/// Inline base direction of a node (`rtl:`/`ltr:` variants, logical sides).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Direction {
    #[default]
    Ltr,
    Rtl,
}

/// A box side; logical sides map to physical ones by [`Direction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
    InlineStart,
    InlineEnd,
}

impl Side {
    pub const ALL: &'static [Self] = &[Self::Top, Self::Right, Self::Bottom, Self::Left];
    pub const X: &'static [Self] = &[Self::Left, Self::Right];
    pub const Y: &'static [Self] = &[Self::Top, Self::Bottom];

    #[must_use]
    pub fn physical(self, direction: Direction) -> Self {
        match (self, direction) {
            (Self::InlineStart, Direction::Ltr) | (Self::InlineEnd, Direction::Rtl) => Self::Left,
            (Self::InlineStart, Direction::Rtl) | (Self::InlineEnd, Direction::Ltr) => Self::Right,
            (side, _) => side,
        }
    }
}

/// A box corner; logical corners map to physical ones by [`Direction`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Corner {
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
    pub const ALL: &'static [Self] = &[
        Self::TopLeft,
        Self::TopRight,
        Self::BottomRight,
        Self::BottomLeft,
    ];

    #[must_use]
    pub fn physical(self, direction: Direction) -> Self {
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
pub enum LengthOrAuto {
    Length(Length),
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Size {
    Length(Length),
    Auto,
    MinContent,
    MaxContent,
    FitContent,
    /// `max-w-none`.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Static,
    Relative,
    Absolute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
    Double,
    Hidden,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexDirection {
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlexWrap {
    NoWrap,
    Wrap,
    WrapReverse,
}

/// `align-items` / `align-self`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Auto,
    Start,
    End,
    Center,
    Baseline,
    Stretch,
}

/// `justify-content` / `align-content`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Distribute {
    Normal,
    Start,
    End,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
    Stretch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontStyle {
    Normal,
    Italic,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineHeight {
    Normal,
    /// Unitless multiplier of the font size.
    Multiplier(f32),
    Length(Length),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextDecorationLine {
    None,
    Underline,
    Overline,
    LineThrough,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTransform {
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhiteSpace {
    Normal,
    NoWrap,
    Pre,
    PreLine,
    PreWrap,
    BreakSpaces,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverflowWrap {
    Normal,
    BreakWord,
    Anywhere,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordBreak {
    Normal,
    BreakAll,
    KeepAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hyphens {
    None,
    Manual,
    Auto,
}

/// Simplified `font-variant-numeric` (one value, last wins).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericVariant {
    Normal,
    TabularNums,
    ProportionalNums,
    LiningNums,
    OldstyleNums,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overflow {
    Visible,
    Hidden,
    Clip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOverflow {
    Clip,
    Ellipsis,
}

/// `break-before` / `break-after` (CSS Fragmentation 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakBetween {
    Auto,
    Avoid,
    AvoidPage,
    Page,
    Left,
    Right,
    Recto,
    Verso,
    Column,
    AvoidColumn,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakInside {
    Auto,
    Avoid,
    AvoidPage,
    AvoidColumn,
}

/// One grid track breadth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrackBreadth {
    Length(Length),
    Fr(f32),
    Auto,
    MinContent,
    MaxContent,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Track {
    Breadth(TrackBreadth),
    MinMax(TrackBreadth, TrackBreadth),
}

/// `grid-template-columns` / `grid-template-rows` with `repeat()` expanded.
#[derive(Debug, Clone, PartialEq)]
pub enum GridTemplate {
    None,
    Tracks(Arc<[Track]>),
}

/// A grid placement line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridLine {
    Auto,
    Line(i16),
    Span(u16),
}

/// A typed declaration produced by one utility class.
#[derive(Debug, Clone, PartialEq)]
pub enum Decl {
    Display(Display),
    Position(Position),
    Inset(Side, LengthOrAuto),
    Width(Size),
    Height(Size),
    MinWidth(Size),
    MinHeight(Size),
    MaxWidth(Size),
    MaxHeight(Size),
    Margin(Side, LengthOrAuto),
    Padding(Side, Length),
    BorderWidth(Side, Length),
    BorderColor(Side, Color),
    BorderStyle(BorderStyle),
    Radius(Corner, Length),
    BackgroundColor(Color),
    Opacity(f32),
    FlexDirection(FlexDirection),
    FlexWrap(FlexWrap),
    FlexGrow(f32),
    FlexShrink(f32),
    FlexBasis(Size),
    AlignItems(Align),
    AlignSelf(Align),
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
    LineHeight(LineHeight),
    LetterSpacing(Length),
    /// Emitted by every font-size utility (`text-sm`, `text-sm/6`, `text-[10pt]`).
    FontSizePairs(FontSizePairs),
    TextAlign(TextAlign),
    TextDecorationLine(TextDecorationLine),
    TextDecorationColor(Color),
    TextTransform(TextTransform),
    WhiteSpace(WhiteSpace),
    OverflowWrap(OverflowWrap),
    WordBreak(WordBreak),
    Hyphens(Hyphens),
    NumericVariant(NumericVariant),
    Overflow(Overflow),
    TextOverflow(TextOverflow),
    BreakBefore(BreakBetween),
    BreakAfter(BreakBetween),
    BreakInside(BreakInside),
    Widows(u16),
    Orphans(u16),
    RepeatHeader(bool),
}

/// Line height, letter spacing and weight that come with a font-size utility.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FontSizePairs {
    /// `text-sm/6`: set directly, like Tailwind's `line-height: calc(…)`.
    pub modifier_line_height: Option<LineHeight>,
    /// `--text-sm--line-height` and friends from the theme.
    pub line_height: Option<LineHeight>,
    pub letter_spacing: Option<Length>,
    pub font_weight: Option<u16>,
}

/// Per-side values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edges<T> {
    pub top: Option<T>,
    pub right: Option<T>,
    pub bottom: Option<T>,
    pub left: Option<T>,
}

impl<T> Default for Edges<T> {
    fn default() -> Self {
        Self {
            top: None,
            right: None,
            bottom: None,
            left: None,
        }
    }
}

impl<T> Edges<T> {
    fn set(&mut self, side: Side, direction: Direction, value: T) {
        match side.physical(direction) {
            Side::Top => self.top = Some(value),
            Side::Right => self.right = Some(value),
            Side::Bottom => self.bottom = Some(value),
            Side::Left | Side::InlineStart | Side::InlineEnd => self.left = Some(value),
        }
    }
}

/// Per-corner values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corners<T> {
    pub top_left: Option<T>,
    pub top_right: Option<T>,
    pub bottom_right: Option<T>,
    pub bottom_left: Option<T>,
}

impl<T> Default for Corners<T> {
    fn default() -> Self {
        Self {
            top_left: None,
            top_right: None,
            bottom_right: None,
            bottom_left: None,
        }
    }
}

impl<T> Corners<T> {
    fn set(&mut self, corner: Corner, direction: Direction, value: T) {
        match corner.physical(direction) {
            Corner::TopRight => self.top_right = Some(value),
            Corner::BottomRight => self.bottom_right = Some(value),
            Corner::BottomLeft => self.bottom_left = Some(value),
            _ => self.top_left = Some(value),
        }
    }
}

/// The style a class list computes for one node. `None` means "not set by
/// `className`": layout applies inheritance and initial values.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ComputedStyle {
    pub display: Option<Display>,
    pub position: Option<Position>,
    pub inset: Edges<LengthOrAuto>,
    pub width: Option<Size>,
    pub height: Option<Size>,
    pub min_width: Option<Size>,
    pub min_height: Option<Size>,
    pub max_width: Option<Size>,
    pub max_height: Option<Size>,
    pub margin: Edges<LengthOrAuto>,
    pub padding: Edges<Length>,
    pub border_width: Edges<Length>,
    pub border_color: Edges<Color>,
    pub border_style: Option<BorderStyle>,
    pub border_radius: Corners<Length>,
    pub background_color: Option<Color>,
    pub opacity: Option<f32>,
    pub flex_direction: Option<FlexDirection>,
    pub flex_wrap: Option<FlexWrap>,
    pub flex_grow: Option<f32>,
    pub flex_shrink: Option<f32>,
    pub flex_basis: Option<Size>,
    pub align_items: Option<Align>,
    pub align_self: Option<Align>,
    pub align_content: Option<Distribute>,
    pub justify_content: Option<Distribute>,
    pub row_gap: Option<Length>,
    pub column_gap: Option<Length>,
    pub grid_template_columns: Option<GridTemplate>,
    pub grid_template_rows: Option<GridTemplate>,
    pub grid_column_start: Option<GridLine>,
    pub grid_column_end: Option<GridLine>,
    pub grid_row_start: Option<GridLine>,
    pub grid_row_end: Option<GridLine>,
    pub order: Option<i32>,
    pub color: Option<Color>,
    pub font_family: Option<Arc<[Box<str>]>>,
    pub font_size: Option<Length>,
    pub font_weight: Option<u16>,
    pub font_style: Option<FontStyle>,
    pub line_height: Option<LineHeight>,
    pub letter_spacing: Option<Length>,
    pub text_align: Option<TextAlign>,
    pub text_decoration_line: Option<TextDecorationLine>,
    pub text_decoration_color: Option<Color>,
    pub text_transform: Option<TextTransform>,
    pub white_space: Option<WhiteSpace>,
    pub overflow_wrap: Option<OverflowWrap>,
    pub word_break: Option<WordBreak>,
    pub hyphens: Option<Hyphens>,
    pub numeric_variant: Option<NumericVariant>,
    pub overflow: Option<Overflow>,
    pub text_overflow: Option<TextOverflow>,
    pub break_before: Option<BreakBetween>,
    pub break_after: Option<BreakBetween>,
    pub break_inside: Option<BreakInside>,
    pub widows: Option<u16>,
    pub orphans: Option<u16>,
    pub repeat_header: Option<bool>,
}

impl ComputedStyle {
    /// Applies one declaration; a later call for the same property wins.
    /// Font-size pairs need cascade state and go through [`Cascade`].
    fn apply(&mut self, decl: &Decl, direction: Direction) {
        match decl {
            Decl::Display(value) => self.display = Some(*value),
            Decl::Position(value) => self.position = Some(*value),
            Decl::Inset(side, value) => self.inset.set(*side, direction, *value),
            Decl::Width(value) => self.width = Some(*value),
            Decl::Height(value) => self.height = Some(*value),
            Decl::MinWidth(value) => self.min_width = Some(*value),
            Decl::MinHeight(value) => self.min_height = Some(*value),
            Decl::MaxWidth(value) => self.max_width = Some(*value),
            Decl::MaxHeight(value) => self.max_height = Some(*value),
            Decl::Margin(side, value) => self.margin.set(*side, direction, *value),
            Decl::Padding(side, value) => self.padding.set(*side, direction, *value),
            Decl::BorderWidth(side, value) => self.border_width.set(*side, direction, *value),
            Decl::BorderColor(side, value) => self.border_color.set(*side, direction, *value),
            Decl::BorderStyle(value) => self.border_style = Some(*value),
            Decl::Radius(corner, value) => self.border_radius.set(*corner, direction, *value),
            Decl::BackgroundColor(value) => self.background_color = Some(*value),
            Decl::Opacity(value) => self.opacity = Some(*value),
            Decl::FlexDirection(value) => self.flex_direction = Some(*value),
            Decl::FlexWrap(value) => self.flex_wrap = Some(*value),
            Decl::FlexGrow(value) => self.flex_grow = Some(*value),
            Decl::FlexShrink(value) => self.flex_shrink = Some(*value),
            Decl::FlexBasis(value) => self.flex_basis = Some(*value),
            Decl::AlignItems(value) => self.align_items = Some(*value),
            Decl::AlignSelf(value) => self.align_self = Some(*value),
            Decl::AlignContent(value) => self.align_content = Some(*value),
            Decl::JustifyContent(value) => self.justify_content = Some(*value),
            Decl::RowGap(value) => self.row_gap = Some(*value),
            Decl::ColumnGap(value) => self.column_gap = Some(*value),
            Decl::GridTemplateColumns(value) => self.grid_template_columns = Some(value.clone()),
            Decl::GridTemplateRows(value) => self.grid_template_rows = Some(value.clone()),
            Decl::GridColumnStart(value) => self.grid_column_start = Some(*value),
            Decl::GridColumnEnd(value) => self.grid_column_end = Some(*value),
            Decl::GridRowStart(value) => self.grid_row_start = Some(*value),
            Decl::GridRowEnd(value) => self.grid_row_end = Some(*value),
            Decl::Order(value) => self.order = Some(*value),
            Decl::Color(value) => self.color = Some(*value),
            Decl::FontFamily(value) => self.font_family = Some(Arc::clone(value)),
            Decl::FontSize(value) => self.font_size = Some(*value),
            Decl::FontWeight(value) => self.font_weight = Some(*value),
            Decl::FontStyle(value) => self.font_style = Some(*value),
            Decl::LineHeight(value) => self.line_height = Some(*value),
            Decl::LetterSpacing(value) => self.letter_spacing = Some(*value),
            Decl::FontSizePairs(_) => {}
            Decl::TextAlign(value) => self.text_align = Some(*value),
            Decl::TextDecorationLine(value) => self.text_decoration_line = Some(*value),
            Decl::TextDecorationColor(value) => self.text_decoration_color = Some(*value),
            Decl::TextTransform(value) => self.text_transform = Some(*value),
            Decl::WhiteSpace(value) => self.white_space = Some(*value),
            Decl::OverflowWrap(value) => self.overflow_wrap = Some(*value),
            Decl::WordBreak(value) => self.word_break = Some(*value),
            Decl::Hyphens(value) => self.hyphens = Some(*value),
            Decl::NumericVariant(value) => self.numeric_variant = Some(*value),
            Decl::Overflow(value) => self.overflow = Some(*value),
            Decl::TextOverflow(value) => self.text_overflow = Some(*value),
            Decl::BreakBefore(value) => self.break_before = Some(*value),
            Decl::BreakAfter(value) => self.break_after = Some(*value),
            Decl::BreakInside(value) => self.break_inside = Some(*value),
            Decl::Widows(value) => self.widows = Some(*value),
            Decl::Orphans(value) => self.orphans = Some(*value),
            Decl::RepeatHeader(value) => self.repeat_header = Some(*value),
        }
    }
}

/// Cascade state for one node. Tailwind v4 emits `text-sm` as
/// `line-height: var(--tw-leading, var(--text-sm--line-height))`, so an explicit
/// `leading-*` (and `tracking-*`, `font-*` weights) beats the font size's
/// paired value in any order, while every font-size utility replaces the line
/// height an earlier one set. This keeps results identical to what
/// tailwind-merge leaves in a class list.
#[derive(Debug, Default)]
pub(crate) struct Cascade {
    style: ComputedStyle,
    leading: Option<LineHeight>,
    tracking: Option<Length>,
    weight: Option<u16>,
}

impl Cascade {
    pub(crate) fn apply(&mut self, decl: &Decl, direction: Direction) {
        match decl {
            Decl::LineHeight(value) => {
                self.leading = Some(*value);
                self.style.line_height = Some(*value);
            }
            Decl::LetterSpacing(value) => {
                self.tracking = Some(*value);
                self.style.letter_spacing = Some(*value);
            }
            Decl::FontWeight(value) => {
                self.weight = Some(*value);
                self.style.font_weight = Some(*value);
            }
            Decl::FontSizePairs(pairs) => {
                self.style.line_height = pairs
                    .modifier_line_height
                    .or(self.leading)
                    .or(pairs.line_height);
                self.style.letter_spacing = self.tracking.or(pairs.letter_spacing);
                self.style.font_weight = self.weight.or(pairs.font_weight);
            }
            other => self.style.apply(other, direction),
        }
    }

    pub(crate) fn finish(self) -> ComputedStyle {
        self.style
    }
}
