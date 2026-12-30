//! The cascade: declarations of one node, applied in the documented order, give
//! its [`ComputedStyle`].

use std::sync::Arc;

use super::align::{Align, Distribute};
use super::background::BackgroundStyle;
use super::between::BetweenStyle;
use super::color::Color;
use super::decl::{
    AspectRatio, BorderStyle, BreakBetween, BreakInside, Columns, Corner, Decl, Direction, Display,
    FlexDirection, FlexWrap, FontStyle, GridLine, GridTemplate, Hyphens, LengthOrAuto, LineHeight,
    NumericVariant, ObjectFit, ObjectPosition, Overflow, Position, Side, Size, TextAlign,
    TextDecorationLine, TextDecorationStyle, TextOverflow, TextTransform, TextWrapStyle,
    VerticalAlign,
};
use super::gradient::GradientStyle;
use super::list::ListStyle;
use super::shadow::ShadowStyle;
use super::transform::TransformStyle;
use super::units::Length;
use crate::ir::{FontSynthesis, OverflowWrap, WordBreak};
use crate::text::{
    FontVariation, NumericFigures, NumericFractions, NumericSpacing, NumericVariants, TextWrapMode,
    WhiteSpaceCollapse,
};

/// Per-side values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Edges<T> {
    pub(crate) top: Option<T>,
    pub(crate) right: Option<T>,
    pub(crate) bottom: Option<T>,
    pub(crate) left: Option<T>,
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
    /// Whether no side has a value.
    pub(crate) fn is_empty(&self) -> bool {
        self.top.is_none() && self.right.is_none() && self.bottom.is_none() && self.left.is_none()
    }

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
pub(crate) struct Corners<T> {
    pub(crate) top_left: Option<T>,
    pub(crate) top_right: Option<T>,
    pub(crate) bottom_right: Option<T>,
    pub(crate) bottom_left: Option<T>,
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
    /// Whether no corner has a value.
    pub(crate) fn is_empty(&self) -> bool {
        self.top_left.is_none()
            && self.top_right.is_none()
            && self.bottom_right.is_none()
            && self.bottom_left.is_none()
    }

    fn set(&mut self, corner: Corner, direction: Direction, value: T) {
        match corner.physical(direction) {
            Corner::TopRight => self.top_right = Some(value),
            Corner::BottomRight => self.bottom_right = Some(value),
            Corner::BottomLeft => self.bottom_left = Some(value),
            _ => self.top_left = Some(value),
        }
    }
}

/// The specified style of one node: what its class list and typed `style`
/// set. `None` means "not set": styling applies inheritance and initial
/// values. Layout reads the box, flex, grid, paging and text properties.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ComputedStyle {
    pub(crate) sets_inherited: bool,
    pub(crate) display: Option<Display>,
    pub(crate) position: Option<Position>,
    pub(crate) inset: Edges<LengthOrAuto>,
    pub(crate) width: Option<Size>,
    pub(crate) height: Option<Size>,
    pub(crate) min_width: Option<Size>,
    pub(crate) min_height: Option<Size>,
    pub(crate) max_width: Option<Size>,
    pub(crate) max_height: Option<Size>,
    pub(crate) aspect_ratio: Option<AspectRatio>,
    pub(crate) margin: Edges<LengthOrAuto>,
    pub(crate) padding: Edges<Length>,
    pub(crate) border_width: Edges<Length>,
    pub(crate) border_color: Edges<Color>,
    pub(crate) border_style: Option<BorderStyle>,
    pub(crate) border_radius: Corners<Length>,
    /// What the node sets on its children. Boxed, since few boxes have it.
    pub(crate) between: Option<Box<BetweenStyle>>,
    pub(crate) outline_width: Option<Length>,
    pub(crate) outline_color: Option<Color>,
    pub(crate) outline_style: Option<BorderStyle>,
    pub(crate) outline_offset: Option<Length>,
    pub(crate) background_color: Option<Color>,
    /// Boxed, since few boxes have one.
    pub(crate) gradient: Option<Box<GradientStyle>>,
    /// Boxed, since few boxes have one.
    pub(crate) background: Option<Box<BackgroundStyle>>,
    pub(crate) opacity: Option<f32>,
    pub(crate) visible: Option<bool>,
    /// Boxed, since few boxes have one.
    pub(crate) shadow: Option<Box<ShadowStyle>>,
    /// Boxed, since few boxes have one.
    pub(crate) transform: Option<Box<TransformStyle>>,
    pub(crate) flex_direction: Option<FlexDirection>,
    pub(crate) flex_wrap: Option<FlexWrap>,
    pub(crate) flex_grow: Option<f32>,
    pub(crate) flex_shrink: Option<f32>,
    pub(crate) flex_basis: Option<Size>,
    pub(crate) align_items: Option<Align>,
    pub(crate) align_self: Option<Align>,
    pub(crate) justify_items: Option<Align>,
    pub(crate) justify_self: Option<Align>,
    pub(crate) align_content: Option<Distribute>,
    pub(crate) justify_content: Option<Distribute>,
    pub(crate) row_gap: Option<Length>,
    pub(crate) column_gap: Option<Length>,
    pub(crate) grid_template_columns: Option<GridTemplate>,
    pub(crate) grid_template_rows: Option<GridTemplate>,
    pub(crate) grid_column_start: Option<GridLine>,
    pub(crate) grid_column_end: Option<GridLine>,
    pub(crate) grid_row_start: Option<GridLine>,
    pub(crate) grid_row_end: Option<GridLine>,
    pub(crate) order: Option<i32>,
    pub(crate) color: Option<Color>,
    pub(crate) font_family: Option<Arc<[Box<str>]>>,
    pub(crate) font_size: Option<Length>,
    pub(crate) font_weight: Option<u16>,
    pub(crate) font_style: Option<FontStyle>,
    pub(crate) font_synthesis: Option<FontSynthesis>,
    pub(crate) font_stretch: Option<f32>,
    pub(crate) font_variation_settings: Option<Arc<[FontVariation]>>,
    pub(crate) line_height: Option<LineHeight>,
    pub(crate) letter_spacing: Option<Length>,
    pub(crate) text_indent: Option<Length>,
    pub(crate) text_align: Option<TextAlign>,
    /// `text-decoration-line`; `Some(None)` is `none`.
    pub(crate) text_decoration_line: Option<Option<TextDecorationLine>>,
    pub(crate) text_decoration_style: Option<TextDecorationStyle>,
    pub(crate) text_decoration_color: Option<Color>,
    pub(crate) text_decoration_thickness: Option<LengthOrAuto>,
    pub(crate) text_underline_offset: Option<LengthOrAuto>,
    pub(crate) text_transform: Option<TextTransform>,
    pub(crate) white_space_collapse: Option<WhiteSpaceCollapse>,
    pub(crate) text_wrap_mode: Option<TextWrapMode>,
    pub(crate) overflow_wrap: Option<OverflowWrap>,
    pub(crate) word_break: Option<WordBreak>,
    pub(crate) hyphens: Option<Hyphens>,
    pub(crate) text_wrap_style: Option<TextWrapStyle>,
    /// `font-variant-numeric` of the element's own utilities.
    pub(crate) numeric: Option<NumericVariants>,
    pub(crate) overflow: Option<Overflow>,
    pub(crate) text_overflow: Option<TextOverflow>,
    /// `line-clamp`; `Some(None)` is `none`.
    pub(crate) line_clamp: Option<Option<u16>>,
    pub(crate) columns: Option<Columns>,
    /// Boxed, since few boxes have one.
    pub(crate) list: Option<Box<ListStyle>>,
    pub(crate) break_before: Option<BreakBetween>,
    pub(crate) break_after: Option<BreakBetween>,
    pub(crate) break_inside: Option<BreakInside>,
    pub(crate) widows: Option<u16>,
    pub(crate) orphans: Option<u16>,
    pub(crate) repeat_header: Option<bool>,
    /// Whether the borders of a table collapse.
    pub(crate) border_collapse: Option<bool>,
    pub(crate) object_fit: Option<ObjectFit>,
    pub(crate) object_position: Option<ObjectPosition>,
    pub(crate) vertical_align: Option<VerticalAlign>,
}

impl ComputedStyle {
    /// The columns that the content of a block box flows in. Flex and grid
    /// containers have none, as in CSS.
    pub(crate) fn block_columns(&self) -> Option<Columns> {
        let is_block = !matches!(
            self.display,
            Some(Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid)
        );
        self.columns
            .filter(|columns| is_block && *columns != Columns::default())
    }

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
            Decl::AspectRatio(value) => self.aspect_ratio = Some(*value),
            Decl::Margin(side, value) => self.margin.set(*side, direction, *value),
            Decl::Padding(side, value) => self.padding.set(*side, direction, *value),
            Decl::BorderWidth(side, value) => self.border_width.set(*side, direction, *value),
            Decl::BorderColor(side, value) => self.border_color.set(*side, direction, *value),
            Decl::BorderStyle(value) => self.border_style = Some(*value),
            // Needs its origin and goes through [`Cascade`] as well.
            Decl::Between(_) => {}
            Decl::Radius(corner, value) => self.border_radius.set(*corner, direction, *value),
            Decl::OutlineWidth(value) => self.outline_width = Some(*value),
            Decl::OutlineColor(value) => self.outline_color = Some(*value),
            Decl::OutlineStyle(value) => self.outline_style = Some(*value),
            Decl::OutlineOffset(value) => self.outline_offset = Some(*value),
            Decl::BackgroundColor(value) => self.background_color = Some(*value),
            Decl::BackgroundImage(value) => {
                self.gradient
                    .get_or_insert_default()
                    .image
                    .clone_from(value);
            }
            Decl::GradientColor(stop, value) => {
                self.gradient.get_or_insert_default().stop_mut(*stop).color =
                    value.as_deref().copied();
            }
            Decl::GradientPosition(stop, value) => {
                self.gradient
                    .get_or_insert_default()
                    .stop_mut(*stop)
                    .position = Some(*value);
            }
            Decl::Background(value) => self.background.get_or_insert_default().apply(*value),
            Decl::Opacity(value) => self.opacity = Some(*value),
            Decl::Visible(value) => self.visible = Some(*value),
            Decl::Shadow(value) => self.shadow.get_or_insert_default().apply(value),
            Decl::Transform(value) => self.transform.get_or_insert_default().apply(*value),
            Decl::FlexDirection(value) => self.flex_direction = Some(*value),
            Decl::FlexWrap(value) => self.flex_wrap = Some(*value),
            Decl::FlexGrow(value) => self.flex_grow = Some(*value),
            Decl::FlexShrink(value) => self.flex_shrink = Some(*value),
            Decl::FlexBasis(value) => self.flex_basis = Some(*value),
            Decl::AlignItems(value) => self.align_items = Some(*value),
            Decl::AlignSelf(value) => self.align_self = Some(*value),
            Decl::JustifyItems(value) => self.justify_items = Some(*value),
            Decl::JustifySelf(value) => self.justify_self = Some(*value),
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
            Decl::FontSynthesis(value) => self.font_synthesis = Some(*value),
            Decl::FontStretch(value) => self.font_stretch = Some(*value),
            Decl::FontVariationSettings(value) => {
                self.font_variation_settings = Some(Arc::clone(value));
            }
            Decl::LineHeight(value) => self.line_height = Some(*value),
            Decl::LetterSpacing(value) => self.letter_spacing = Some(*value),
            Decl::TextIndent(value) => self.text_indent = Some(*value),
            Decl::FontSizePairs(_) => {}
            Decl::TextAlign(value) => self.text_align = Some(*value),
            Decl::TextDecorationLine(value) => self.text_decoration_line = Some(*value),
            Decl::TextDecorationStyle(value) => self.text_decoration_style = Some(*value),
            Decl::TextDecorationColor(value) => self.text_decoration_color = Some(*value),
            Decl::TextDecorationThickness(value) => self.text_decoration_thickness = Some(*value),
            Decl::TextUnderlineOffset(value) => self.text_underline_offset = Some(*value),
            Decl::TextTransform(value) => self.text_transform = Some(*value),
            Decl::WhiteSpaceCollapse(value) => self.white_space_collapse = Some(*value),
            Decl::TextWrapMode(value) => self.text_wrap_mode = Some(*value),
            Decl::OverflowWrap(value) => self.overflow_wrap = Some(*value),
            Decl::WordBreak(value) => self.word_break = Some(*value),
            Decl::Hyphens(value) => self.hyphens = Some(*value),
            Decl::TextWrapStyle(value) => self.text_wrap_style = Some(*value),
            Decl::NumericVariant(value) => {
                let numeric = self.numeric.get_or_insert_default();
                match value {
                    NumericVariant::Normal => *numeric = NumericVariants::default(),
                    NumericVariant::LiningNums => numeric.figures = NumericFigures::Lining,
                    NumericVariant::OldstyleNums => numeric.figures = NumericFigures::Oldstyle,
                    NumericVariant::ProportionalNums => {
                        numeric.spacing = NumericSpacing::Proportional;
                    }
                    NumericVariant::TabularNums => numeric.spacing = NumericSpacing::Tabular,
                    NumericVariant::DiagonalFractions => {
                        numeric.fractions = NumericFractions::Diagonal;
                    }
                    NumericVariant::StackedFractions => {
                        numeric.fractions = NumericFractions::Stacked;
                    }
                    NumericVariant::Ordinal => numeric.ordinal = true,
                    NumericVariant::SlashedZero => numeric.slashed_zero = true,
                }
            }
            Decl::Overflow(value) => self.overflow = Some(*value),
            Decl::TextOverflow(value) => self.text_overflow = Some(*value),
            Decl::LineClamp(value) => self.line_clamp = Some(*value),
            Decl::Columns(value) => self.columns = Some(*value),
            Decl::ListStyleType(value) => {
                self.list.get_or_insert_default().kind = Some(value.clone());
            }
            Decl::ListStylePosition(value) => {
                self.list.get_or_insert_default().position = Some(*value);
            }
            Decl::BreakBefore(value) => self.break_before = Some(*value),
            Decl::BreakAfter(value) => self.break_after = Some(*value),
            Decl::BreakInside(value) => self.break_inside = Some(*value),
            Decl::Widows(value) => self.widows = Some(*value),
            Decl::Orphans(value) => self.orphans = Some(*value),
            Decl::RepeatHeader(value) => self.repeat_header = Some(*value),
            Decl::BorderCollapse(value) => self.border_collapse = Some(*value),
            Decl::ObjectFit(value) => self.object_fit = Some(*value),
            Decl::ObjectPosition(value) => self.object_position = Some(*value),
            Decl::VerticalAlign(value) => self.vertical_align = Some(*value),
        }
    }
}

/// Where a declaration comes from; typed `style` properties sit between
/// normal and `!important` class rules, like inline styles in CSS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    Class,
    Inline,
    /// An `!important` class.
    Important,
}

/// Cascade state for one node. Tailwind v4 emits `text-sm` as
/// `line-height: var(--tw-leading, var(--text-sm--line-height))`, so an explicit
/// `leading-*` (and `tracking-*`, `font-*` weights) beats the font size's
/// paired value in any order, while every font-size utility replaces the line
/// height an earlier one set. This keeps results identical to what
/// tailwind-merge leaves in a class list. Typed `style` properties set the
/// plain CSS properties, not Tailwind's `--tw-*` variables. A font size
/// without a paired value (or `/` modifier) emits no declaration for that
/// property, so the last plain one stays, also a typed style's.
#[derive(Debug, Default)]
pub(crate) struct Cascade {
    style: ComputedStyle,
    leading: Option<LineHeight>,
    tracking: Option<Length>,
    weight: Option<u16>,
    /// The last plain declarations of any origin.
    declared_line_height: Option<LineHeight>,
    declared_letter_spacing: Option<Length>,
    declared_font_weight: Option<u16>,
}

impl Cascade {
    pub(crate) fn apply(&mut self, decl: &Decl, origin: Origin, direction: Direction) {
        let from_class = origin != Origin::Inline;
        match decl {
            Decl::LineHeight(value) => {
                if from_class {
                    self.leading = Some(*value);
                }
                self.declared_line_height = Some(*value);
                self.style.line_height = Some(*value);
            }
            Decl::LetterSpacing(value) => {
                if from_class {
                    self.tracking = Some(*value);
                }
                self.declared_letter_spacing = Some(*value);
                self.style.letter_spacing = Some(*value);
            }
            Decl::FontWeight(value) => {
                if from_class {
                    self.weight = Some(*value);
                }
                self.declared_font_weight = Some(*value);
                self.style.font_weight = Some(*value);
            }
            Decl::FontSizePairs(pairs) => {
                self.style.line_height = match pairs.modifier_line_height {
                    Some(modifier) => Some(modifier),
                    None if pairs.line_height.is_some() => self.leading.or(pairs.line_height),
                    None => self.declared_line_height,
                };
                self.style.letter_spacing = match pairs.letter_spacing {
                    Some(paired) => Some(self.tracking.unwrap_or(paired)),
                    None => self.declared_letter_spacing,
                };
                self.style.font_weight = match pairs.font_weight {
                    Some(paired) => Some(self.weight.unwrap_or(paired)),
                    None => self.declared_font_weight,
                };
            }
            Decl::Between(decl) => self
                .style
                .between
                .get_or_insert_default()
                .apply(*decl, origin == Origin::Important),
            other => self.style.apply(other, direction),
        }
    }

    pub(crate) fn finish(self) -> ComputedStyle {
        let mut style = self.style;
        style.sets_inherited = style.position == Some(Position::Absolute)
            || style.color.is_some()
            || style.font_family.is_some()
            || style.font_size.is_some()
            || style.font_weight.is_some()
            || style.font_style.is_some()
            || style.font_synthesis.is_some()
            || style.font_stretch.is_some()
            || style.font_variation_settings.is_some()
            || style.line_height.is_some()
            || style.letter_spacing.is_some()
            || style.text_indent.is_some()
            || style.text_align.is_some()
            || style.text_decoration_line.is_some()
            || style.text_underline_offset.is_some()
            || style.visible.is_some()
            || style.text_transform.is_some()
            || style.white_space_collapse.is_some()
            || style.text_wrap_mode.is_some()
            || style.word_break.is_some()
            || style.overflow_wrap.is_some()
            || style.hyphens.is_some()
            || style.text_wrap_style.is_some()
            || style.widows.is_some()
            || style.orphans.is_some()
            || style.numeric.is_some()
            || style.list.is_some();
        style
    }
}
