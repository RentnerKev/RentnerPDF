//! Paint properties of a box: background and border colors, the border
//! line style and corner radii. Border widths come from the laid-out box,
//! so `%` and `em` widths are already resolved; radii resolve against the
//! box's size when it is painted.

use super::paint::BorderLine;
use crate::display::Fill;
use crate::style::{BorderStyle, Length, NodeStyle, Rgba};

pub(super) fn fill(color: Rgba) -> Fill {
    Fill {
        r: color.r,
        g: color.g,
        b: color.b,
        opacity: color.a,
    }
}

/// Background, per-side border colors, border line style and radii;
/// `None` colors paint nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Decoration {
    pub(super) background: Option<Fill>,
    /// Top, right, bottom, left.
    pub(super) borders: [Option<Fill>; 4],
    pub(super) line: BorderLine,
    /// Top left, top right, bottom right, bottom left, as specified.
    pub(super) radii: [Length; 4],
}

impl Decoration {
    pub(super) fn new(style: &NodeStyle, taffy_style: &taffy::Style) -> Self {
        let computed = &style.computed;
        let visible = |color: Rgba| (color.a > 0.0).then(|| fill(color));
        let background = computed
            .background_color
            .and_then(|color| visible(color.resolve(style.color)));
        let border = taffy_style.border;
        let has_width =
            |width: taffy::LengthPercentage| width != taffy::LengthPercentage::length(0.0);
        // Tailwind's preflight sets `border-color: currentColor`.
        let side = |color: Option<crate::style::Color>, width: taffy::LengthPercentage| {
            if !has_width(width) {
                return None;
            }
            visible(color.map_or(style.color, |color| color.resolve(style.color)))
        };
        let colors = &computed.border_color;
        let line = match computed.border_style {
            Some(BorderStyle::Dashed) => BorderLine::Dashed,
            Some(BorderStyle::Dotted) => BorderLine::Dotted,
            Some(BorderStyle::Double) => BorderLine::Double,
            Some(BorderStyle::Solid | BorderStyle::Hidden | BorderStyle::None) | None => {
                BorderLine::Solid
            }
        };
        let corners = &computed.border_radius;
        let radii = [
            corners.top_left,
            corners.top_right,
            corners.bottom_right,
            corners.bottom_left,
        ]
        .map(|radius| radius.unwrap_or(Length::ZERO));
        Self {
            background,
            borders: [
                side(colors.top, border.top),
                side(colors.right, border.right),
                side(colors.bottom, border.bottom),
                side(colors.left, border.left),
            ],
            line,
            radii,
        }
    }

    /// Whether the box paints a background or a border.
    pub(super) fn is_visible(&self) -> bool {
        self.background.is_some() || self.borders.iter().any(Option::is_some)
    }

    /// Whether a corner may be round; radii also shape the clip of
    /// `overflow: hidden` and the content of images.
    pub(super) fn has_radius(&self) -> bool {
        self.radii
            .iter()
            .any(|radius| radius.pt > 0.0 || radius.percent > 0.0 || radius.em > 0.0)
    }

    /// Whether layout keeps the decoration of a box.
    pub(super) fn is_needed(&self) -> bool {
        self.is_visible() || self.has_radius()
    }
}
