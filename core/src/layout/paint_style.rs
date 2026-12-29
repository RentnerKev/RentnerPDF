//! Paint properties of a box: background and border colors, a gradient, shadows, the
//! border line style, corner radii and the outline. Border widths come from the laid-out box,
//! so `%` and `em` widths are already resolved; radii resolve against the
//! box's size when it is painted.

use std::sync::Arc;

use super::background::BackgroundImage;
use super::box_style::{BoxStyle, Dimension};
use super::paint::BorderLine;
use crate::display::Fill;
use crate::style::{BorderStyle, BoxShadow, ComputedStyle, Gradient, Length, Rgba};

pub(super) fn fill(color: Rgba) -> Fill {
    Fill {
        r: color.r,
        g: color.g,
        b: color.b,
        opacity: color.a,
    }
}

/// The outline of a box, drawn around its border box over the content.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Outline {
    pub(super) fill: Fill,
    pub(super) line: BorderLine,
    /// Line width in points; positive.
    pub(super) width: f32,
    /// Points between the border edge and the line; negative inside.
    pub(super) offset: f32,
}

impl Outline {
    /// CSS's initial `outline-width: medium`: 3px, as in browsers.
    const MEDIUM: Length = Length::pt(2.25);

    /// The outline Tailwind's classes ask for: a width (`outline-2`) alone
    /// draws a solid line, a style (`outline-dashed`) alone has the initial
    /// width, and a color or an offset alone draw nothing.
    fn new(computed: &ComputedStyle, color: Rgba, font_size: f32) -> Option<Self> {
        let line = match (computed.outline_style, computed.outline_width) {
            (Some(BorderStyle::None | BorderStyle::Hidden), _) | (None, None) => return None,
            (style, _) => border_line(style),
        };
        let color = computed
            .outline_color
            .map_or(color, |outline| outline.resolve(color));
        let length = |length: Length| length.resolve(0.0, font_size);
        let outline = Self {
            fill: fill(color),
            line,
            width: length(computed.outline_width.unwrap_or(Self::MEDIUM)),
            offset: length(computed.outline_offset.unwrap_or(Length::ZERO)),
        };
        (color.a > 0.0 && outline.width > 0.0).then_some(outline)
    }
}

fn border_line(style: Option<BorderStyle>) -> BorderLine {
    match style {
        Some(BorderStyle::Dashed) => BorderLine::Dashed,
        Some(BorderStyle::Dotted) => BorderLine::Dotted,
        Some(BorderStyle::Double) => BorderLine::Double,
        Some(BorderStyle::Solid | BorderStyle::Hidden | BorderStyle::None) | None => {
            BorderLine::Solid
        }
    }
}

/// Background color and gradient, shadows, per-side border colors, border line style, radii and
/// outline; `None` colors paint nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Decoration {
    pub(super) background: Option<Fill>,
    /// Painted over the background color.
    pub(super) gradient: Option<Arc<Gradient>>,
    /// Painted over the gradient. It belongs to the node, not to its style.
    pub(super) image: Option<Arc<BackgroundImage>>,
    /// In paint order: outer ones below the background, inset ones above it.
    pub(super) shadows: Box<[BoxShadow]>,
    /// Top, right, bottom, left.
    pub(super) borders: [Option<Fill>; 4],
    pub(super) line: BorderLine,
    /// Top left, top right, bottom right, bottom left, as specified.
    pub(super) radii: [Length; 4],
    /// Whether a corner may be round; radii also shape the clip of
    /// `overflow: hidden` and the content of images.
    pub(super) has_radius: bool,
    /// Boxed, since few boxes have one.
    pub(super) outline: Option<Box<Outline>>,
}

impl Decoration {
    pub(super) fn new(
        computed: &ComputedStyle,
        color: Rgba,
        font_size: f32,
        box_style: &BoxStyle,
        gradient: Option<Arc<Gradient>>,
    ) -> Self {
        let visible = |color: Rgba| (color.a > 0.0).then(|| fill(color));
        let background = computed
            .background_color
            .and_then(|background| visible(background.resolve(color)));
        let border = box_style.border;
        let has_width = |width| width != Dimension::ZERO;
        // Tailwind's preflight sets `border-color: currentColor`.
        let side = |border: Option<crate::style::Color>, width: Dimension| {
            if !has_width(width) {
                return None;
            }
            visible(border.map_or(color, |border| border.resolve(color)))
        };
        let colors = &computed.border_color;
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
            gradient,
            image: None,
            shadows: computed
                .shadow
                .as_deref()
                .map(|shadow| shadow.resolve(color, font_size).into())
                .unwrap_or_default(),
            borders: [
                side(colors.top, border.top),
                side(colors.right, border.right),
                side(colors.bottom, border.bottom),
                side(colors.left, border.left),
            ],
            line: border_line(computed.border_style),
            has_radius: radii
                .iter()
                .any(|radius| radius.pt > 0.0 || radius.percent > 0.0 || radius.em > 0.0),
            radii,
            outline: Outline::new(computed, color, font_size).map(Box::new),
        }
    }

    /// Whether the box paints a background, a shadow, a border or an outline.
    pub(super) fn is_visible(&self) -> bool {
        self.background.is_some()
            || self.gradient.is_some()
            || self.image.is_some()
            || !self.shadows.is_empty()
            || self.borders.iter().any(Option::is_some)
            || self.outline.is_some()
    }

    /// Whether layout keeps the decoration of a box.
    pub(super) fn is_needed(&self) -> bool {
        self.is_visible() || self.has_radius
    }
}
