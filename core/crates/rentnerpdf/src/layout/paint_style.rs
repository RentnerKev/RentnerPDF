//! Paint properties of a box: background and border colors. Border widths
//! come from the laid-out box, so `%` and `em` widths are already resolved.

use crate::display::Fill;
use crate::style::{NodeStyle, Rgba};

pub(super) fn fill(color: Rgba) -> Fill {
    Fill {
        r: color.r,
        g: color.g,
        b: color.b,
        opacity: color.a,
    }
}

/// Background and per-side border colors; `None` paints nothing.
/// Borders are drawn solid and corners square until the display list has
/// strokes and paths (`border-dashed`, `rounded-*`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Decoration {
    pub(super) background: Option<Fill>,
    /// Top, right, bottom, left.
    pub(super) borders: [Option<Fill>; 4],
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
        Self {
            background,
            borders: [
                side(colors.top, border.top),
                side(colors.right, border.right),
                side(colors.bottom, border.bottom),
                side(colors.left, border.left),
            ],
        }
    }

    pub(super) fn is_visible(&self) -> bool {
        self.background.is_some() || self.borders.iter().any(Option::is_some)
    }
}
