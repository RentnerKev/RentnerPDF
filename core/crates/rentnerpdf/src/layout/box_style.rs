//! Layout properties shared by boxes with the same computed style, role and font size.

use super::geometry::{Rect, Size};
use crate::style::{
    Align, BorderStyle, ComputedStyle, Direction, Display as CssDisplay, Distribute, Edges,
    FlexDirection, FlexWrap, GridLine, GridTemplate, Length, LengthOrAuto, Overflow, Position,
    Size as CssSize, Track,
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
    Text,
    Image,
    TablePart,
}

pub(super) struct StyleInput<'a> {
    pub style: &'a ComputedStyle,
    pub font_size: f32,
    pub role: NodeRole,
    pub direction: Direction,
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
    pub margin: Rect<Dimension>,
    pub padding: Rect<Dimension>,
    pub border: Rect<Dimension>,
    pub overflow: Overflow,
    pub gap: Size<Dimension>,
    pub flex_direction: FlexDirection,
    pub flex_wrap: FlexWrap,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Dimension,
    pub align_items: Align,
    pub align_self: Align,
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
            parent.align_items
        } else {
            self.align_self
        }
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
        overflow: style.overflow.unwrap_or(Overflow::Visible),
        gap: Size {
            width: style.column_gap.map_or(Dimension::ZERO, length),
            height: style.row_gap.map_or(Dimension::ZERO, length),
        },
        flex_direction: style.flex_direction.unwrap_or(FlexDirection::Row),
        flex_wrap: style.flex_wrap.unwrap_or(FlexWrap::NoWrap),
        flex_grow: style.flex_grow.unwrap_or(0.0).max(0.0),
        flex_shrink: style.flex_shrink.unwrap_or(1.0).max(0.0),
        flex_basis: dimension(style.flex_basis),
        align_items: style
            .align_items
            .filter(|&value| value != Align::Auto)
            .unwrap_or(Align::Stretch),
        align_self: style.align_self.unwrap_or(Align::Auto),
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
