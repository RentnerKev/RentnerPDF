//! Layout properties shared by boxes with the same computed style, role and font size.

use super::columns::ColumnStyle;
use super::geometry::{Rect, Size};
use crate::style::{
    Align, AspectRatio, BorderStyle, ComputedStyle, Direction, Display as CssDisplay, Distribute,
    Edges, FlexDirection, FlexWrap, GridLine, GridTemplate, Length, LengthOrAuto, Overflow,
    Position, Size as CssSize, Track, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum NodeRole {
    Root {
        width: f32,
        padding_left: f32,
        padding_right: f32,
        min_height: f32,
    },
    Container,
    Table,
    Text,
    Image,
    TablePart,
}

pub(super) struct StyleInput<'a> {
    pub style: &'a ComputedStyle,
    pub font_size: f32,
    pub role: NodeRole,
    pub direction: Direction,
    /// Whether the content of the box may flow in columns.
    pub may_have_columns: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Dimension {
    #[default]
    Auto,
    Length {
        points: f32,
        fraction: f32,
    },
    MinContent,
    MaxContent,
    FitContent,
}

impl Dimension {
    pub const ZERO: Self = Self::points(0.0);

    pub const fn points(points: f32) -> Self {
        Self::Length {
            points,
            fraction: 0.0,
        }
    }

    fn from_length(length: Length, font_size: f32) -> Self {
        let points = length.pt + length.em * font_size;
        let fraction = length.percent / 100.0;
        if points.is_finite() && fraction.is_finite() {
            Self::Length { points, fraction }
        } else {
            Self::ZERO
        }
    }

    pub fn resolve(self, basis: Option<f32>) -> Option<f32> {
        match self {
            Self::Length {
                points,
                fraction: 0.0,
            } => Some(points),
            Self::Length { points, fraction } => basis.map(|basis| points + fraction * basis),
            _ => None,
        }
    }

    pub fn is_auto(self) -> bool {
        self == Self::Auto
    }

    /// Whether the content decides the size.
    pub fn is_content(self) -> bool {
        matches!(self, Self::MinContent | Self::MaxContent | Self::FitContent)
    }
}

impl Rect<Dimension> {
    pub fn resolve(self, basis: Option<f32>) -> Rect<f32> {
        self.map(|length| length.resolve(basis).unwrap_or(0.0))
    }

    pub fn non_negative(self, basis: Option<f32>) -> Rect<f32> {
        self.resolve(basis).map(|value| value.max(0.0))
    }
}

impl Size<Dimension> {
    pub fn resolve(self, basis: Size<Option<f32>>) -> Size<Option<f32>> {
        Size {
            width: self.width.resolve(basis.width),
            height: self.height.resolve(basis.height),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Display {
    None,
    Block,
    FlowRoot,
    Flex,
    Grid,
}

#[derive(Clone, Debug)]
pub(super) struct BoxStyle {
    pub display: Display,
    pub direction: Direction,
    pub position: Position,
    pub inset: Rect<Dimension>,
    pub size: Size<Dimension>,
    pub min_size: Size<Dimension>,
    pub max_size: Size<Dimension>,
    /// The border box's width over its height (`aspect-*`); `None` for
    /// tables and their parts, which their content sizes, and for images
    /// that keep their own ratio.
    pub aspect_ratio: Option<f32>,
    pub margin: Rect<Dimension>,
    pub padding: Rect<Dimension>,
    pub border: Rect<Dimension>,
    /// `border-hidden`: no line where the borders of a table collapse.
    pub hides_borders: bool,
    /// Whether the box is a table with collapsed borders.
    pub collapses_borders: bool,
    pub overflow: Overflow,
    /// The opacity of the box with everything in it, from 0 to 1; that of a
    /// page is in its template.
    pub opacity: f32,
    /// `None` for `none` and for pages. Boxed, since few boxes have one.
    pub transform: Option<Box<Transform>>,
    /// Whether the box is a row or a cell of a table.
    pub is_table_part: bool,
    pub gap: Size<Dimension>,
    /// The columns of a block container; `None` for all other boxes.
    pub columns: Option<ColumnStyle>,
    pub flex_direction: FlexDirection,
    pub flex_wrap: FlexWrap,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Dimension,
    /// `None` is `normal`: it stretches items like `stretch`, except those
    /// of a grid with an aspect ratio.
    pub align_items: Option<Align>,
    pub align_self: Align,
    /// Along the row, for the items of a grid; `None` is `normal`.
    pub justify_items: Option<Align>,
    pub justify_self: Align,
    pub align_content: Distribute,
    pub justify_content: Distribute,
    pub grid_template_columns: std::sync::Arc<[Track]>,
    pub grid_template_rows: std::sync::Arc<[Track]>,
    pub grid_column: [GridLine; 2],
    pub grid_row: [GridLine; 2],
}

impl BoxStyle {
    pub fn align(&self, parent: &Self) -> Align {
        if self.align_self == Align::Auto {
            parent.align_items.unwrap_or(Align::Stretch)
        } else {
            self.align_self
        }
    }

    /// Whether the box aligns itself or its children at their baselines.
    pub fn aligns_baselines(&self) -> bool {
        self.align_self == Align::Baseline || self.align_items == Some(Align::Baseline)
    }

    /// Whether an item of the box `parent` is in its row where its baseline
    /// meets those of others. Automatic margins take the free space first.
    pub fn is_at_baseline(&self, parent: &Self) -> bool {
        self.align(parent) == Align::Baseline
            && !self.margin.top.is_auto()
            && !self.margin.bottom.is_auto()
    }

    /// Where an item of the grid `parent` is in its columns.
    pub fn justify(&self, parent: &Self) -> Align {
        if self.justify_self == Align::Auto {
            parent.justify_items.unwrap_or(Align::Stretch)
        } else {
            self.justify_self
        }
    }

    /// Whether a minimum or maximum size depends on the content.
    pub fn has_content_limits(&self) -> bool {
        [self.min_size, self.max_size]
            .iter()
            .any(|size| size.width.is_content() || size.height.is_content())
    }

    /// Whether the minimum or maximum height depends on the content.
    pub fn limits_height_to_content(&self) -> bool {
        self.min_size.height.is_content() || self.max_size.height.is_content()
    }

    /// Whether the minimum or maximum width depends on the available space
    /// as well as on the content.
    pub fn has_fitting_limits(&self) -> bool {
        self.min_size.width == Dimension::FitContent || self.max_size.width == Dimension::FitContent
    }

    /// Whether the height depends on that of the parent (`h-full`).
    pub fn is_percentage_tall(&self) -> bool {
        matches!(self.size.height, Dimension::Length { .. })
            && self.size.height.resolve(None).is_none()
    }

    /// Whether an item of the grid `parent` without a width fills its
    /// columns.
    pub fn fills_columns(&self, parent: &Self) -> bool {
        self.justify(parent) == Align::Stretch
            && !(self.margin.left.is_auto() || self.margin.right.is_auto())
    }

    /// Whether an item of the grid `parent` fills its columns because a class
    /// asks for it: then an image does too, and an aspect ratio does not
    /// change the width.
    pub fn is_stretched_across(&self, parent: &Self) -> bool {
        let is_asked_for = self.justify_self != Align::Auto || parent.justify_items.is_some();
        is_asked_for && self.fills_columns(parent)
    }

    /// The width of an item that fills columns with room for `width`. Limits
    /// of the height count through the aspect ratio, unless a class asks to
    /// fill the columns.
    pub fn width_in_columns(&self, parent: &Self, width: f32, area: Size<Option<f32>>) -> f32 {
        if self.is_stretched_across(parent) {
            width
        } else {
            self.transfer_height_limits(width, area)
        }
    }

    /// Whether an item of the grid `parent` is as wide as its content,
    /// instead of filling its columns or having a length.
    pub fn fits_content_across(&self, parent: &Self) -> bool {
        self.size.width.is_content() || self.size.width.is_auto() && !self.fills_columns(parent)
    }

    /// Whether the item stretches only because nothing else is asked for.
    pub fn stretches_by_default(&self, parent: &Self) -> bool {
        self.align_self == Align::Auto && parent.align_items.is_none()
    }

    /// Whether the box takes its width from its height through its aspect
    /// ratio, instead of filling the space it is given.
    pub fn width_follows_height(&self, parent: Size<Option<f32>>) -> bool {
        self.aspect_ratio.is_some()
            && self.size.width.is_auto()
            && self.size.height.resolve(parent.height).is_some()
    }

    /// The width of the box, if it is no known length, within the minimum
    /// and maximum height, seen through the aspect ratio (CSS Sizing 4
    /// §5.1.2). A percentage of an unknown width counts as automatic.
    pub fn transfer_height_limits(&self, width: f32, parent: Size<Option<f32>>) -> f32 {
        if self.size.width.resolve(parent.width).is_some() {
            return width;
        }
        self.limit_through_ratio(width, parent)
    }

    /// `width` within the widths that the minimum and maximum height have
    /// through the aspect ratio.
    pub fn limit_through_ratio(&self, width: f32, parent: Size<Option<f32>>) -> f32 {
        let Some(ratio) = self.aspect_ratio else {
            return width;
        };
        let limit = |height: Dimension| {
            height
                .resolve(parent.height)
                .map(|height| height.max(0.0) * ratio)
                .filter(|width| width.is_finite())
        };
        width
            .min(limit(self.max_size.height).unwrap_or(f32::INFINITY))
            .max(limit(self.min_size.height).unwrap_or(0.0))
    }
}

pub(super) fn convert(input: &StyleInput<'_>) -> BoxStyle {
    let style = input.style;
    let length = |value| Dimension::from_length(value, input.font_size);
    let dimension = |value| match value {
        Some(CssSize::Length(value)) => length(value),
        Some(CssSize::MinContent) => Dimension::MinContent,
        Some(CssSize::MaxContent) => Dimension::MaxContent,
        Some(CssSize::FitContent) => Dimension::FitContent,
        _ => Dimension::Auto,
    };
    let lengths = |edges: &Edges<Length>| {
        let side = |value: Option<Length>| value.map_or(Dimension::ZERO, length);
        Rect {
            left: side(edges.left),
            right: side(edges.right),
            top: side(edges.top),
            bottom: side(edges.bottom),
        }
    };
    let lengths_or_auto = |edges: &Edges<LengthOrAuto>, fallback| {
        let side = |value| match value {
            Some(LengthOrAuto::Length(value)) => length(value),
            Some(LengthOrAuto::Auto) => Dimension::Auto,
            None => fallback,
        };
        Rect {
            left: side(edges.left),
            right: side(edges.right),
            top: side(edges.top),
            bottom: side(edges.bottom),
        }
    };
    let root = matches!(input.role, NodeRole::Root { .. });
    let display = match (style.display, input.role) {
        (Some(CssDisplay::None), _) if !root => Display::None,
        (_, NodeRole::Text | NodeRole::Image) => Display::Block,
        (Some(CssDisplay::Flex | CssDisplay::InlineFlex), _) => Display::Flex,
        (Some(CssDisplay::Grid | CssDisplay::InlineGrid), _) => Display::Grid,
        _ if root => Display::FlowRoot,
        _ => Display::Block,
    };
    let mut position = style.position.unwrap_or(Position::Static);
    if root || input.role == NodeRole::TablePart && position == Position::Absolute {
        position = Position::Static;
    }
    let template = |value: &Option<GridTemplate>| match value {
        Some(GridTemplate::Tracks(tracks)) => tracks.clone(),
        _ => std::sync::Arc::default(),
    };

    let mut out = BoxStyle {
        display,
        direction: input.direction,
        position,
        inset: if position == Position::Absolute {
            lengths_or_auto(&style.inset, Dimension::Auto)
        } else {
            Rect::all(Dimension::Auto)
        },
        size: Size {
            width: dimension(style.width),
            height: dimension(style.height),
        },
        min_size: Size {
            width: dimension(style.min_width),
            height: dimension(style.min_height),
        },
        max_size: Size {
            width: dimension(style.max_width),
            height: dimension(style.max_height),
        },
        aspect_ratio: match (style.aspect_ratio, input.role) {
            (
                Some(AspectRatio::Ratio(ratio)),
                NodeRole::Container | NodeRole::Text | NodeRole::Image,
            )
            | (Some(AspectRatio::AutoOr(ratio)), NodeRole::Container | NodeRole::Text) => {
                Some(ratio)
            }
            _ => None,
        },
        margin: if input.role == NodeRole::TablePart {
            Rect::all(Dimension::ZERO)
        } else {
            lengths_or_auto(&style.margin, Dimension::ZERO)
        },
        padding: lengths(&style.padding),
        border: if matches!(
            style.border_style,
            Some(BorderStyle::None | BorderStyle::Hidden)
        ) {
            Rect::all(Dimension::ZERO)
        } else {
            lengths(&style.border_width)
        },
        hides_borders: style.border_style == Some(BorderStyle::Hidden),
        collapses_borders: input.role == NodeRole::Table && style.border_collapse == Some(true),
        overflow: style.overflow.unwrap_or(Overflow::Visible),
        opacity: if root {
            1.0
        } else {
            style.opacity.unwrap_or(1.0)
        },
        transform: style
            .transform
            .as_deref()
            .filter(|_| !root)
            .and_then(|transform| transform.resolve(input.font_size))
            .map(Box::new),
        is_table_part: input.role == NodeRole::TablePart,
        gap: Size {
            width: style.column_gap.map_or(Dimension::ZERO, length),
            height: style.row_gap.map_or(Dimension::ZERO, length),
        },
        columns: None,
        flex_direction: style.flex_direction.unwrap_or(FlexDirection::Row),
        flex_wrap: style.flex_wrap.unwrap_or(FlexWrap::NoWrap),
        flex_grow: style.flex_grow.unwrap_or(0.0).max(0.0),
        flex_shrink: style.flex_shrink.unwrap_or(1.0).max(0.0),
        flex_basis: dimension(style.flex_basis),
        align_items: style.align_items.filter(|&value| value != Align::Auto),
        align_self: style.align_self.unwrap_or(Align::Auto),
        justify_items: style.justify_items.filter(|&value| value != Align::Auto),
        justify_self: style.justify_self.unwrap_or(Align::Auto),
        align_content: style.align_content.unwrap_or(Distribute::Normal),
        justify_content: style.justify_content.unwrap_or(Distribute::Normal),
        grid_template_columns: template(&style.grid_template_columns),
        grid_template_rows: template(&style.grid_template_rows),
        grid_column: [
            style.grid_column_start.unwrap_or(GridLine::Auto),
            style.grid_column_end.unwrap_or(GridLine::Auto),
        ],
        grid_row: [
            style.grid_row_start.unwrap_or(GridLine::Auto),
            style.grid_row_end.unwrap_or(GridLine::Auto),
        ],
    };
    if input.may_have_columns
        && matches!(out.display, Display::Block | Display::FlowRoot)
        && let Some(columns) = style.block_columns()
    {
        out.columns = Some(ColumnStyle {
            count: columns.count,
            width: columns.width.and_then(|width| length(width).resolve(None)),
        });
        // Margins of the content stay inside.
        out.display = Display::FlowRoot;
        if style.column_gap.is_none() {
            // `normal` is 1em between columns.
            out.gap.width = Dimension::points(input.font_size);
        }
    }
    if input.role == NodeRole::Image && style.max_width.is_none() {
        out.max_size.width = Dimension::Length {
            points: 0.0,
            fraction: 1.0,
        };
    }
    if let NodeRole::Root {
        width,
        padding_left,
        padding_right,
        min_height,
    } = input.role
    {
        out.margin = Rect::all(Dimension::ZERO);
        out.border = Rect::all(Dimension::ZERO);
        out.padding = Rect {
            left: Dimension::points(padding_left),
            right: Dimension::points(padding_right),
            top: Dimension::ZERO,
            bottom: Dimension::ZERO,
        };
        out.size = Size {
            width: Dimension::points(width),
            height: Dimension::Auto,
        };
        out.min_size = Size {
            width: Dimension::Auto,
            height: Dimension::points(min_height),
        };
        out.max_size = Size::default();
    }
    out
}
