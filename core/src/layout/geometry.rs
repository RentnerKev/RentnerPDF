//! Border-box geometry in unrounded PDF points.

use std::ops::Add;

use super::tree::BoxId;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Size<T> {
    pub width: T,
    pub height: T,
}

impl<T> Size<T> {
    pub fn map<U>(self, mut convert: impl FnMut(T) -> U) -> Size<U> {
        Size {
            width: convert(self.width),
            height: convert(self.height),
        }
    }
}

impl Size<Option<f32>> {
    pub const NONE: Self = Self {
        width: None,
        height: None,
    };
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Rect<T> {
    pub left: T,
    pub right: T,
    pub top: T,
    pub bottom: T,
}

impl<T: Copy> Rect<T> {
    pub const fn all(value: T) -> Self {
        Self {
            left: value,
            right: value,
            top: value,
            bottom: value,
        }
    }

    pub fn map<U>(self, mut convert: impl FnMut(T) -> U) -> Rect<U> {
        Rect {
            left: convert(self.left),
            right: convert(self.right),
            top: convert(self.top),
            bottom: convert(self.bottom),
        }
    }
}

impl Rect<f32> {
    pub fn horizontal_axis_sum(self) -> f32 {
        self.left + self.right
    }
    pub fn vertical_axis_sum(self) -> f32 {
        self.top + self.bottom
    }
}

impl Add for Rect<f32> {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            left: self.left + other.left,
            right: self.right + other.right,
            top: self.top + other.top,
            bottom: self.bottom + other.bottom,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Layout {
    pub location: Point,
    pub size: Size<f32>,
    pub padding: Rect<f32>,
    pub border: Rect<f32>,
    pub margin: Rect<f32>,
}

impl Layout {
    pub fn content_box_width(self) -> f32 {
        self.size.width
            - self.padding.left
            - self.padding.right
            - self.border.left
            - self.border.right
    }

    pub fn content_box_height(self) -> f32 {
        self.size.height
            - self.padding.top
            - self.padding.bottom
            - self.border.top
            - self.border.bottom
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum AvailableSpace {
    Definite(f32),
    MinContent,
    /// `MinContent` in which text that can end with an ellipsis is no wider
    /// than the ellipsis: table columns shrink to it.
    CutContent,
    MaxContent,
}

impl AvailableSpace {
    pub fn limited(self, inset: f32) -> Self {
        match self {
            Self::Definite(value) => Self::Definite((value - inset).max(0.0)),
            intrinsic => intrinsic,
        }
    }

    pub fn definite(self) -> Option<f32> {
        match self {
            Self::Definite(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_minimum(self) -> bool {
        matches!(self, Self::MinContent | Self::CutContent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RunMode {
    ComputeSize,
    /// Measures the box and finds its first baseline.
    FindBaseline,
    PerformLayout,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RequestedAxis {
    Horizontal,
    Vertical,
    Both,
}

/// Which of a box's own size properties a request applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum OwnSizes {
    All,
    /// All but the preferred width and the aspect ratio: the intrinsic
    /// minimum of a flex item is measured independently of its preferred
    /// width, then limited by that preferred width.
    Limits,
    /// None: the answer is the size of the content, which content-based
    /// minimum and maximum sizes stand for.
    Content,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LayoutInput {
    pub run_mode: RunMode,
    pub axis: RequestedAxis,
    pub known_dimensions: Size<Option<f32>>,
    pub parent_size: Size<Option<f32>>,
    pub available_space: Size<AvailableSpace>,
    pub own_sizes: OwnSizes,
    /// A block in normal flow can share its margins with its children.
    pub collapse: bool,
}

impl LayoutInput {
    pub fn new(parent_size: Size<Option<f32>>) -> Self {
        Self {
            run_mode: RunMode::ComputeSize,
            axis: RequestedAxis::Both,
            known_dimensions: Size::NONE,
            parent_size,
            own_sizes: OwnSizes::All,
            available_space: parent_size
                .map(|size| size.map_or(AvailableSpace::MaxContent, AvailableSpace::Definite)),
            collapse: false,
        }
    }

    /// Asks a flex or grid item with `margin` for its size in `area`. If its
    /// content sets its width, that has the room between the margins.
    pub fn item(area: Size<Option<f32>>, margin: Rect<f32>) -> Self {
        let mut query = Self::new(area);
        let space = query.available_space.width;
        query.available_space.width = space.limited(margin.horizontal_axis_sum());
        query
    }

    pub fn intrinsic(parent: Size<Option<f32>>, width: AvailableSpace) -> Self {
        Self {
            axis: RequestedAxis::Horizontal,
            available_space: Size {
                width,
                height: AvailableSpace::MaxContent,
            },
            ..Self::new(parent)
        }
    }

    pub fn place(self) -> bool {
        self.run_mode == RunMode::PerformLayout
    }

    /// Whether the answer depends on where the boxes inside are.
    pub fn needs_positions(self) -> bool {
        self.run_mode != RunMode::ComputeSize
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Margins {
    positive: f32,
    negative: f32,
}

impl Margins {
    pub fn with(self, value: f32) -> Self {
        Self {
            positive: self.positive.max(value),
            negative: self.negative.min(value),
        }
    }
    pub fn merge(self, other: Self) -> Self {
        Self {
            positive: self.positive.max(other.positive),
            negative: self.negative.min(other.negative),
        }
    }
    pub fn value(self) -> f32 {
        self.positive + self.negative
    }
}

/// An absolute descendant and its static position in the current coordinate system.
#[derive(Clone, Copy, Debug)]
pub(super) struct Candidate {
    pub id: BoxId,
    pub origin: Point,
    /// `origin.x` is the right edge of the static position, which a box
    /// without horizontal insets ends at: its parent flows right to left.
    pub end: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct LayoutOutput {
    pub size: Size<f32>,
    pub before: Margins,
    pub after: Margins,
    pub through: bool,
    /// The first baseline of the box from its top edge, if it has one and
    /// the request needs positions. Texts only have one in a document that
    /// aligns boxes at theirs.
    pub baseline: Option<f32>,
    pub oof_candidates: Vec<Candidate>,
}

impl LayoutOutput {
    pub fn from_outer_size(size: Size<f32>) -> Self {
        Self {
            size,
            ..Self::default()
        }
    }
}

pub(super) fn translate(candidates: &mut [Candidate], origin: Point) {
    for candidate in candidates {
        candidate.origin.x += origin.x;
        candidate.origin.y += origin.y;
    }
}

pub(super) fn clamp_size(value: f32, min: Option<f32>, max: Option<f32>, inset: f32) -> f32 {
    value
        .min(max.unwrap_or(f32::INFINITY))
        .max(min.unwrap_or(0.0))
        .max(inset)
}
