//! Image leaves: atomic replaced boxes like an HTML `<img>` with Tailwind's
//! preflight (`display: block; max-width: 100%; height: auto`), for raster
//! images and SVGs.
//!
//! The natural size comes from the image header (one image pixel per CSS
//! pixel, 0.75 pt) or the SVG's size in user units. Layout gives the box
//! CSS's used size of a replaced element with a natural aspect ratio (CSS 2.2
//! §10.3.2, §10.4, §10.6.2); `object-fit` and `object-position` place the
//! content in the content box when it is painted. Without them, an SVG fits
//! by its own `preserveAspectRatio`.

use std::sync::Arc;

use super::box_style::BoxStyle;
use super::geometry::{LayoutInput, OwnSizes, Size as BoxSize};

use crate::display::{Fill, FillRule, FilledPath, VectorPath};
use crate::style::{ComputedStyle, ObjectFit, ObjectPosition, Size};

/// Points per CSS pixel.
const PT_PER_PX: f32 = 0.75;

/// What an image or SVG node draws, as layout needs it.
pub(super) struct Natural {
    /// Natural width and height in CSS pixels; both positive.
    pub(super) width: f32,
    pub(super) height: f32,
    /// How the content fits a box of another aspect ratio without
    /// `object-fit` and `object-position` styles.
    pub(super) fit: ObjectFit,
    pub(super) position: ObjectPosition,
    pub(super) tint: Option<Tint>,
}

/// The path of a drawing that is painted in the text color of its node.
#[derive(Clone)]
pub(super) struct Tint {
    /// In CSS pixels at the natural size of the drawing.
    pub(super) path: Arc<VectorPath>,
    pub(super) rule: FillRule,
    pub(super) fill: Fill,
    /// Whether the path may leave the drawing, which clips it.
    pub(super) overflows: bool,
}

pub(crate) struct ImageLeaf {
    /// Index of the image or SVG in the render's asset buffers.
    pub(super) asset: u32,
    /// Natural width and height in points; both are positive.
    natural: (f32, f32),
    fit: ObjectFit,
    position: ObjectPosition,
    /// `width` or `max-width` is a percentage (the preflight `max-width:
    /// 100%` included): a compressible replaced element, which counts as
    /// zero wide for the smallest width of the boxes around it, so columns
    /// can shrink it (CSS Sizing 3 §5.2.2). A minimum from its content, such
    /// as `min-w-fit`, keeps its width.
    compressible: bool,
    tint: Option<Tint>,
}

/// Where the image is drawn, relative to the content box's origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Placement {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) width: f32,
    pub(super) height: f32,
    /// The image extends beyond the content box and must be clipped to it
    /// (`object-cover`, `object-none`).
    pub(super) clip: bool,
}

impl ImageLeaf {
    pub(super) fn new(asset: u32, natural: &Natural, style: &ComputedStyle) -> Self {
        let percentage = |size: Option<Size>| matches!(size, Some(Size::Length(length)) if length.percent != 0.0);
        let fits_content = matches!(
            style.min_width,
            Some(Size::MinContent | Size::MaxContent | Size::FitContent)
        );
        Self {
            asset,
            natural: (natural.width * PT_PER_PX, natural.height * PT_PER_PX),
            fit: style.object_fit.unwrap_or(natural.fit),
            position: style.object_position.unwrap_or(natural.position),
            compressible: (percentage(style.width)
                || style.max_width.is_none()
                || percentage(style.max_width))
                && !fits_content,
            tint: natural.tint.clone(),
        }
    }

    /// The content in the text color of the node, drawn at `x`, `y` with the
    /// size of `placement`; `None` for one with colors of its own.
    pub(super) fn tinted(&self, x: f32, y: f32, placement: &Placement) -> Option<FilledPath> {
        let Tint {
            path, rule, fill, ..
        } = self.tint.as_ref()?;
        let scale = (
            placement.width / self.natural.0 * PT_PER_PX,
            placement.height / self.natural.1 * PT_PER_PX,
        );
        Some(FilledPath {
            path: path.placed((x, y), scale),
            rule: *rule,
            fill: *fill,
        })
    }

    /// Whether what [`Self::tinted`] paints has to be clipped to its place.
    pub(super) fn tint_overflows(&self) -> bool {
        self.tint.as_ref().is_some_and(|tint| tint.overflows)
    }

    /// Whether a layout request is about the smallest width of the boxes
    /// around an image that can shrink, for which only its minimum counts.
    /// The minimum of a flex item, which leaves its own width out, is the
    /// width that follows from its height (CSS Flexbox §4.5).
    pub(super) fn is_compressed(&self, style: &BoxStyle, inputs: &LayoutInput) -> bool {
        let known = inputs.known_dimensions;
        self.compressible
            && known.width.is_none()
            && inputs.available_space.width.is_minimum()
            && (inputs.own_sizes == OwnSizes::All
                || known.height.is_none()
                    && style
                        .size
                        .height
                        .resolve(inputs.parent_size.height)
                        .is_none())
    }

    /// The border-box size for a layout request. Sizes are border-box
    /// (Tailwind's preflight); the natural aspect ratio applies to the
    /// content box, one of the style (`aspect-*`) to the border box.
    /// `min` and `max` are the resolved limits of the style.
    pub(super) fn size(
        &self,
        style: &BoxStyle,
        inputs: &LayoutInput,
        min: BoxSize<Option<f32>>,
        max: BoxSize<Option<f32>>,
    ) -> BoxSize<f32> {
        let parent = inputs.parent_size;
        let edges =
            style.padding.non_negative(parent.width) + style.border.non_negative(parent.width);
        let inset = (edges.horizontal_axis_sum(), edges.vertical_axis_sum());
        let content = |value: Option<f32>, inset: f32| value.map(|value| (value - inset).max(0.0));

        let known = inputs.known_dimensions;
        let min_width = content(min.width, inset.0).unwrap_or(0.0);
        let max_width = content(max.width, inset.0)
            .unwrap_or(f32::INFINITY)
            .max(min_width);
        let min_height = content(min.height, inset.1).unwrap_or(0.0);
        let max_height = content(max.height, inset.1)
            .unwrap_or(f32::INFINITY)
            .max(min_height);
        let width = content(known.width, inset.0).or_else(|| {
            content(
                if inputs.own_sizes == OwnSizes::All {
                    style.size.width.resolve(parent.width)
                } else {
                    None
                },
                inset.0,
            )
            .map(|width| clamp(width, min_width, max_width))
        });
        let height = content(known.height, inset.1).or_else(|| {
            content(style.size.height.resolve(parent.height), inset.1)
                .map(|height| clamp(height, min_height, max_height))
        });

        let (natural_width, natural_height) = self.natural;
        let height_for = |width| self.height_for(width, style, inset);
        let width_for = |height| self.width_for(height, style, inset);
        let (width, height) = match (width, height) {
            (_, height) if self.is_compressed(style, inputs) => {
                (min_width, height.unwrap_or_else(|| height_for(min_width)))
            }
            (Some(width), Some(height)) => (width, height),
            (Some(width), None) => (width, clamp(height_for(width), min_height, max_height)),
            (None, Some(height)) => (clamp(width_for(height), min_width, max_width), height),
            (None, None) if style.aspect_ratio.is_some() => {
                let within = clamp(natural_width, width_for(min_height), width_for(max_height));
                let width = clamp(within, min_width, max_width);
                (width, clamp(height_for(width), min_height, max_height))
            }
            (None, None) => constrain(
                (natural_width, natural_height),
                (min_width, max_width),
                (min_height, max_height),
            ),
        };
        BoxSize {
            width: width + inset.0,
            height: height + inset.1,
        }
    }

    /// The height of a content box `width` wide in the image's ratio.
    fn height_for(&self, width: f32, style: &BoxStyle, inset: (f32, f32)) -> f32 {
        match style.aspect_ratio {
            Some(ratio) => border_box(width, inset.0, 1.0 / ratio, inset.1),
            None => width / (self.natural.0 / self.natural.1),
        }
    }

    /// The width of a content box `height` tall in the image's ratio.
    fn width_for(&self, height: f32, style: &BoxStyle, inset: (f32, f32)) -> f32 {
        match style.aspect_ratio {
            Some(ratio) => border_box(height, inset.1, ratio, inset.0),
            None => height * (self.natural.0 / self.natural.1),
        }
    }

    /// The border-box width that `min`, `max` and `fit` stand for as limits:
    /// the one that follows from `height` or else the natural one, within
    /// the height limits seen through the ratio. All heights are border-box.
    pub(super) fn content_width(
        &self,
        style: &BoxStyle,
        height: Option<f32>,
        (min, max): (Option<f32>, Option<f32>),
        inset: (f32, f32),
    ) -> f32 {
        let width_for = |height: f32| self.width_for((height - inset.1).max(0.0), style, inset);
        let width = height.map_or(self.natural.0, width_for);
        let min = min.map_or(0.0, width_for);
        let max = max.map_or(f32::INFINITY, width_for);
        clamp(width, min, max) + inset.0
    }

    /// The border-box height that `min`, `max` and `fit` stand for as
    /// limits: the one of an image `width` wide, edges included.
    pub(super) fn content_height(&self, style: &BoxStyle, width: f32, inset: (f32, f32)) -> f32 {
        self.height_for((width - inset.0).max(0.0), style, inset) + inset.1
    }

    /// Places the image in a content box of `width` × `height` points by
    /// `object-fit` and `object-position`.
    pub(super) fn placement(&self, width: f32, height: f32) -> Placement {
        let (natural_width, natural_height) = self.natural;
        let contain = (width / natural_width).min(height / natural_height);
        let (drawn_width, drawn_height) = match self.fit {
            ObjectFit::Fill => (width, height),
            ObjectFit::Contain => (natural_width * contain, natural_height * contain),
            ObjectFit::Cover => {
                let cover = (width / natural_width).max(height / natural_height);
                (natural_width * cover, natural_height * cover)
            }
            ObjectFit::None => (natural_width, natural_height),
            ObjectFit::ScaleDown => {
                let scale = contain.min(1.0);
                (natural_width * scale, natural_height * scale)
            }
        };
        let tolerance = super::flow::EPSILON;
        Placement {
            x: (width - drawn_width) * self.position.x,
            y: (height - drawn_height) * self.position.y,
            width: drawn_width,
            height: drawn_height,
            clip: drawn_width > width + tolerance || drawn_height > height + tolerance,
        }
    }
}

/// The content-box size on one axis that gives the border box a size of
/// `factor` times the other axis.
fn border_box(content: f32, inset: f32, factor: f32, other_inset: f32) -> f32 {
    (((content + inset) * factor).min(f32::MAX) - other_inset).max(0.0)
}

/// `value` within `min` and `max`; the minimum wins, as in CSS. Unlike
/// `f32::clamp` it never panics.
fn clamp(value: f32, min: f32, max: f32) -> f32 {
    value.min(max).max(min)
}

/// The used size of a replaced element whose width and height are both
/// `auto`: the natural size, scaled to the min/max constraints while
/// keeping the aspect ratio where they allow it (CSS 2.2 §10.4, table at
/// the end). Maximums are at least the minimums.
fn constrain(
    (width, height): (f32, f32),
    (min_width, max_width): (f32, f32),
    (min_height, max_height): (f32, f32),
) -> (f32, f32) {
    let too_wide = width > max_width;
    let too_narrow = width < min_width;
    let too_tall = height > max_height;
    let too_short = height < min_height;
    let scaled_height = |new_width: f32| new_width * height / width;
    let scaled_width = |new_height: f32| new_height * width / height;
    match (too_wide, too_narrow, too_tall, too_short) {
        (false, false, false, false) => (width, height),
        (true, _, false, false) => (max_width, scaled_height(max_width).max(min_height)),
        (_, true, false, false) => (min_width, scaled_height(min_width).min(max_height)),
        (false, false, true, _) => (scaled_width(max_height).max(min_width), max_height),
        (false, false, _, true) => (scaled_width(min_height).min(max_width), min_height),
        (true, _, true, _) => {
            if max_width / width <= max_height / height {
                (max_width, scaled_height(max_width).max(min_height))
            } else {
                (scaled_width(max_height).max(min_width), max_height)
            }
        }
        (_, true, _, true) => {
            if min_width / width <= min_height / height {
                (scaled_width(min_height).min(max_width), min_height)
            } else {
                (min_width, scaled_height(min_width).min(max_height))
            }
        }
        (_, true, true, _) => (min_width, max_height),
        (true, _, _, true) => (max_width, min_height),
    }
}
