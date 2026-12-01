//! Computed styles as Taffy styles. `em` resolves here against the node's
//! font size; `%` stays relative and mixed lengths such as
//! `calc(100% - 20mm)` become Taffy calc handles into a [`CalcTable`].
//!
//! Display types map to the three layout algorithms: `inline` and
//! `inline-block` lay out as blocks (the IR has no inline content yet),
//! `inline-flex` and `inline-grid` as their block-level forms. Boxes use
//! `border-box` sizing like Tailwind's preflight; `border-style` defaults to
//! `solid` and `none`/`hidden` remove the border widths, as in CSS.

use taffy::style_helpers::{line, span};
use taffy::{
    AlignContent, AlignItems, CalcHandle, Dimension, FlexDirection as TaffyFlexDirection,
    FlexWrap as TaffyFlexWrap, GridPlacement, GridTemplateComponent, LengthPercentage,
    LengthPercentageAuto, MaxTrackSizingFunction, MinTrackSizingFunction,
    Overflow as TaffyOverflow, Point, Rect, TrackSizingFunction,
};

use crate::style::{
    Align, BorderStyle, ComputedStyle, Direction, Display, Distribute, Edges, FlexDirection,
    FlexWrap, GridLine, GridTemplate, Length, LengthOrAuto, Overflow, Position, Size, Track,
    TrackBreadth,
};

/// What a box is in the tree; roots and text leaves get fixed properties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum NodeRole {
    /// The page box. Its vertical padding is the page margin on every page,
    /// so pagination owns it; layout sees the content width and at least one
    /// page of content height, so `grow` and `mt-auto` reach the page bottom
    /// on a page that is not full.
    Root {
        width: f32,
        padding_left: f32,
        padding_right: f32,
        min_height: f32,
    },
    Container,
    Text,
    /// An image: a replaced element with Tailwind's preflight
    /// `max-width: 100%`, so it never overflows its container by default.
    Image,
    /// A table row or cell: placed by the table algorithm, so margins and
    /// absolute positioning have no effect.
    TablePart,
}

pub(super) struct StyleInput<'a> {
    pub(super) style: &'a ComputedStyle,
    pub(super) font_size: f32,
    pub(super) role: NodeRole,
    /// The node's `dir`: right to left reverses flex rows and grid columns
    /// and aligns blocks to the right.
    pub(super) direction: Direction,
}

/// Lengths mixing points and percentages, resolved by Taffy through
/// [`CalcTable::resolve`] once the percentage basis is known.
#[derive(Debug, Default)]
pub(super) struct CalcTable {
    entries: Vec<(f32, f32)>,
}

impl CalcTable {
    fn push(&mut self, points: f32, fraction: f32) -> CalcHandle {
        self.entries.push((points, fraction));
        // Handles must be non-zero with the low three bits clear.
        CalcHandle::from_bits((self.entries.len() as u64) << 3)
    }

    pub(super) fn resolve(&self, handle: CalcHandle, basis: f32) -> f32 {
        usize::try_from(handle.to_bits() >> 3)
            .ok()
            .and_then(|index| index.checked_sub(1))
            .and_then(|index| self.entries.get(index))
            .map_or(0.0, |(points, fraction)| points + fraction * basis)
    }
}

/// A [`Length`] as points plus a fraction of the percentage basis.
fn parts(length: Length, font_size: f32) -> (f32, f32) {
    if !length.is_finite() {
        return (0.0, 0.0);
    }
    let points = length.pt + length.em * font_size;
    let fraction = length.percent / 100.0;
    if points.is_finite() && fraction.is_finite() {
        (points, fraction)
    } else {
        (0.0, 0.0)
    }
}

struct Converter<'a> {
    font_size: f32,
    calc: &'a mut CalcTable,
}

impl Converter<'_> {
    /// Padding and border widths cannot be negative.
    fn non_negative(&mut self, length: Length) -> LengthPercentage {
        match parts(length, self.font_size) {
            (points, 0.0) => LengthPercentage::length(points.max(0.0)),
            (0.0, fraction) => LengthPercentage::percent(fraction.max(0.0)),
            (points, fraction) => LengthPercentage::calc(self.calc.push(points, fraction)),
        }
    }

    fn length_percentage_auto(&mut self, length: Length) -> LengthPercentageAuto {
        match parts(length, self.font_size) {
            (points, 0.0) => LengthPercentageAuto::length(points),
            (0.0, fraction) => LengthPercentageAuto::percent(fraction),
            (points, fraction) => LengthPercentageAuto::calc(self.calc.push(points, fraction)),
        }
    }

    fn length_or_auto(
        &mut self,
        value: Option<LengthOrAuto>,
        default: LengthPercentageAuto,
    ) -> LengthPercentageAuto {
        match value {
            None => default,
            Some(LengthOrAuto::Auto) => LengthPercentageAuto::auto(),
            Some(LengthOrAuto::Length(length)) => self.length_percentage_auto(length),
        }
    }

    fn dimension(&mut self, size: Option<Size>) -> Dimension {
        match size {
            None | Some(Size::Auto | Size::None) => Dimension::auto(),
            Some(Size::MinContent) => Dimension::min_content(),
            Some(Size::MaxContent) => Dimension::max_content(),
            Some(Size::FitContent) => Dimension::fit_content(),
            Some(Size::Length(length)) => match parts(length, self.font_size) {
                (points, 0.0) => Dimension::length(points.max(0.0)),
                (0.0, fraction) => Dimension::percent(fraction.max(0.0)),
                (points, fraction) => Dimension::calc(self.calc.push(points, fraction)),
            },
        }
    }

    /// `min-*` and `max-*` take lengths; keywords behave as `auto` (`none`).
    /// Minimum sizes stay `auto` by default: flex items then do not shrink
    /// below their longest word (Spike A).
    fn min_max(&mut self, size: Option<Size>) -> LengthPercentageAuto {
        match size {
            Some(Size::Length(length)) => self.length_percentage_auto(length),
            _ => LengthPercentageAuto::auto(),
        }
    }

    fn edges_lpa(
        &mut self,
        edges: &Edges<LengthOrAuto>,
        default: LengthPercentageAuto,
    ) -> Rect<LengthPercentageAuto> {
        Rect {
            left: self.length_or_auto(edges.left, default),
            right: self.length_or_auto(edges.right, default),
            top: self.length_or_auto(edges.top, default),
            bottom: self.length_or_auto(edges.bottom, default),
        }
    }

    fn edges_lp(&mut self, edges: &Edges<Length>) -> Rect<LengthPercentage> {
        let mut side = |length: Option<Length>| {
            length.map_or(LengthPercentage::length(0.0), |length| {
                self.non_negative(length)
            })
        };
        Rect {
            left: side(edges.left),
            right: side(edges.right),
            top: side(edges.top),
            bottom: side(edges.bottom),
        }
    }

    fn min_track(&mut self, breadth: TrackBreadth) -> MinTrackSizingFunction {
        match breadth {
            TrackBreadth::Length(length) => match parts(length, self.font_size) {
                (points, 0.0) => MinTrackSizingFunction::length(points.max(0.0)),
                (0.0, fraction) => MinTrackSizingFunction::percent(fraction.max(0.0)),
                (points, fraction) => {
                    MinTrackSizingFunction::calc(self.calc.push(points, fraction))
                }
            },
            // `fr` is not a valid minimum; CSS treats `1fr` as `minmax(auto, 1fr)`.
            TrackBreadth::Fr(_) | TrackBreadth::Auto => MinTrackSizingFunction::auto(),
            TrackBreadth::MinContent => MinTrackSizingFunction::min_content(),
            TrackBreadth::MaxContent => MinTrackSizingFunction::max_content(),
        }
    }

    fn max_track(&mut self, breadth: TrackBreadth) -> MaxTrackSizingFunction {
        match breadth {
            TrackBreadth::Length(length) => match parts(length, self.font_size) {
                (points, 0.0) => MaxTrackSizingFunction::length(points.max(0.0)),
                (0.0, fraction) => MaxTrackSizingFunction::percent(fraction.max(0.0)),
                (points, fraction) => {
                    MaxTrackSizingFunction::calc(self.calc.push(points, fraction))
                }
            },
            TrackBreadth::Fr(fr) => MaxTrackSizingFunction::fr(fr.max(0.0)),
            TrackBreadth::Auto => MaxTrackSizingFunction::auto(),
            TrackBreadth::MinContent => MaxTrackSizingFunction::min_content(),
            TrackBreadth::MaxContent => MaxTrackSizingFunction::max_content(),
        }
    }

    fn template(&mut self, template: Option<&GridTemplate>) -> Vec<GridTemplateComponent<String>> {
        let Some(GridTemplate::Tracks(tracks)) = template else {
            return Vec::new();
        };
        tracks
            .iter()
            .map(|track| {
                let (min, max) = match *track {
                    Track::Breadth(breadth) => (self.min_track(breadth), self.max_track(breadth)),
                    Track::MinMax(min, max) => (self.min_track(min), self.max_track(max)),
                };
                GridTemplateComponent::Single(TrackSizingFunction { min, max })
            })
            .collect()
    }
}

fn placement(value: Option<GridLine>) -> GridPlacement<String> {
    match value {
        None | Some(GridLine::Auto) => GridPlacement::Auto,
        Some(GridLine::Line(index)) => line(index),
        Some(GridLine::Span(count)) => span(count),
    }
}

fn align_items(value: Option<Align>) -> Option<AlignItems> {
    match value? {
        Align::Auto => None,
        Align::Start => Some(AlignItems::FLEX_START),
        Align::End => Some(AlignItems::FLEX_END),
        Align::Center => Some(AlignItems::CENTER),
        Align::Baseline => Some(AlignItems::BASELINE),
        Align::Stretch => Some(AlignItems::STRETCH),
    }
}

/// `justify-content` / `align-content`; Tailwind's `*-start` and `*-end`
/// emit `flex-start` and `flex-end`.
fn distribute(value: Option<Distribute>) -> AlignContent {
    match value {
        None | Some(Distribute::Normal) => AlignContent::NORMAL,
        Some(Distribute::Start) => AlignContent::FLEX_START,
        Some(Distribute::End) => AlignContent::FLEX_END,
        Some(Distribute::Center) => AlignContent::CENTER,
        Some(Distribute::SpaceBetween) => AlignContent::SPACE_BETWEEN,
        Some(Distribute::SpaceAround) => AlignContent::SPACE_AROUND,
        Some(Distribute::SpaceEvenly) => AlignContent::SPACE_EVENLY,
        Some(Distribute::Stretch) => AlignContent::STRETCH,
    }
}

fn display(style: &ComputedStyle, role: NodeRole) -> taffy::Display {
    let specified = style.display;
    match role {
        NodeRole::Text | NodeRole::Image if specified == Some(Display::None) => {
            taffy::Display::None
        }
        NodeRole::Text | NodeRole::Image => taffy::Display::Block,
        NodeRole::Root { .. } | NodeRole::Container | NodeRole::TablePart => match specified {
            Some(Display::Flex | Display::InlineFlex) => taffy::Display::Flex,
            Some(Display::Grid | Display::InlineGrid) => taffy::Display::Grid,
            // A hidden page still produces its page.
            Some(Display::None) if !matches!(role, NodeRole::Root { .. }) => taffy::Display::None,
            // The page box is the root element and establishes a block
            // formatting context, so its children's margins stay inside it.
            _ if matches!(role, NodeRole::Root { .. }) => taffy::Display::FlowRoot,
            _ => taffy::Display::Block,
        },
    }
}

/// The Taffy style of one box.
pub(super) fn convert(input: &StyleInput<'_>, calc: &mut CalcTable) -> taffy::Style {
    let style = input.style;
    let mut converter = Converter {
        font_size: input.font_size,
        calc,
    };
    let mut out = taffy::Style {
        display: display(style, input.role),
        direction: match input.direction {
            Direction::Ltr => taffy::Direction::Ltr,
            Direction::Rtl => taffy::Direction::Rtl,
        },
        ..taffy::Style::DEFAULT
    };

    out.position = match style.position {
        Some(Position::Absolute) => taffy::Position::Absolute,
        Some(Position::Relative) => taffy::Position::Relative,
        Some(Position::Static) | None => taffy::Position::Static,
    };
    // Relative offsets do not move siblings; pagination applies them when painting.
    if out.position == taffy::Position::Absolute {
        out.inset = converter.edges_lpa(&style.inset, LengthPercentageAuto::auto());
    }

    out.size = taffy::Size {
        width: converter.dimension(style.width),
        height: converter.dimension(style.height),
    };
    out.min_size = taffy::Size {
        width: converter.min_max(style.min_width),
        height: converter.min_max(style.min_height),
    };
    out.max_size = taffy::Size {
        width: converter.min_max(style.max_width),
        height: converter.min_max(style.max_height),
    };
    out.margin = converter.edges_lpa(&style.margin, LengthPercentageAuto::length(0.0));
    out.padding = converter.edges_lp(&style.padding);
    let border_visible = !matches!(
        style.border_style,
        Some(BorderStyle::None | BorderStyle::Hidden)
    );
    if border_visible {
        out.border = converter.edges_lp(&style.border_width);
    }
    let overflow = match style.overflow {
        Some(Overflow::Hidden) => TaffyOverflow::Hidden,
        Some(Overflow::Clip) => TaffyOverflow::Clip,
        Some(Overflow::Visible) | None => TaffyOverflow::Visible,
    };
    out.overflow = Point {
        x: overflow,
        y: overflow,
    };

    // Flex and grid container properties.
    out.flex_direction = match style.flex_direction {
        Some(FlexDirection::Row) | None => TaffyFlexDirection::Row,
        Some(FlexDirection::RowReverse) => TaffyFlexDirection::RowReverse,
        Some(FlexDirection::Column) => TaffyFlexDirection::Column,
        Some(FlexDirection::ColumnReverse) => TaffyFlexDirection::ColumnReverse,
    };
    out.flex_wrap = match style.flex_wrap {
        Some(FlexWrap::NoWrap) | None => TaffyFlexWrap::NoWrap,
        Some(FlexWrap::Wrap) => TaffyFlexWrap::Wrap,
        Some(FlexWrap::WrapReverse) => TaffyFlexWrap::WrapReverse,
    };
    if let Some(align) = align_items(style.align_items) {
        out.align_items = align;
    }
    // A non-`normal` align-content would turn a block container into a new
    // block formatting context in Taffy; it only matters for flex and grid.
    if matches!(out.display, taffy::Display::Flex | taffy::Display::Grid) {
        out.align_content = distribute(style.align_content);
    }
    out.justify_content = distribute(style.justify_content);
    out.gap = taffy::Size {
        width: style
            .column_gap
            .map_or(LengthPercentage::length(0.0), |gap| {
                converter.non_negative(gap)
            }),
        height: style.row_gap.map_or(LengthPercentage::length(0.0), |gap| {
            converter.non_negative(gap)
        }),
    };
    out.grid_template_columns = converter.template(style.grid_template_columns.as_ref());
    out.grid_template_rows = converter.template(style.grid_template_rows.as_ref());

    // Flex and grid item properties.
    out.align_self = align_items(style.align_self);
    out.flex_grow = style.flex_grow.unwrap_or(0.0).max(0.0);
    out.flex_shrink = style.flex_shrink.unwrap_or(1.0).max(0.0);
    out.flex_basis = converter.dimension(style.flex_basis);
    out.grid_column = taffy::Line {
        start: placement(style.grid_column_start),
        end: placement(style.grid_column_end),
    };
    out.grid_row = taffy::Line {
        start: placement(style.grid_row_start),
        end: placement(style.grid_row_end),
    };

    if input.role == NodeRole::TablePart {
        if out.position == taffy::Position::Absolute {
            out.position = taffy::Position::Static;
            out.inset = Rect::auto();
        }
        out.margin = Rect::zero();
    }

    if input.role == NodeRole::Image {
        out.item_is_replaced = true;
        if style.max_width.is_none() {
            out.max_size.width = LengthPercentageAuto::percent(1.0);
        }
    }

    if let NodeRole::Root {
        width,
        padding_left,
        padding_right,
        min_height,
    } = input.role
    {
        out.position = taffy::Position::Static;
        out.inset = Rect::auto();
        out.margin = Rect::zero();
        out.border = Rect::zero();
        out.padding = Rect {
            left: LengthPercentage::length(padding_left),
            right: LengthPercentage::length(padding_right),
            top: LengthPercentage::length(0.0),
            bottom: LengthPercentage::length(0.0),
        };
        out.size = taffy::Size {
            width: Dimension::length(width),
            height: Dimension::auto(),
        };
        out.min_size = taffy::Size {
            width: LengthPercentageAuto::auto(),
            height: LengthPercentageAuto::length(min_height),
        };
        out.max_size = taffy::Size::auto();
    }
    out
}
