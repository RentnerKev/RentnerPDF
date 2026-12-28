//! The insets and size limits of a box.

use std::rc::Rc;

use crate::layout::box_style::{BoxStyle, Dimension};
use crate::layout::geometry::{LayoutInput, OwnSizes, Rect, Size, clamp_size};

/// Resolved physical edges and border-box constraints for one measurement.
pub(super) struct Frame {
    pub(super) style: Rc<BoxStyle>,
    pub(super) padding: Rect<f32>,
    pub(super) border: Rect<f32>,
    pub(super) inset: Rect<f32>,
    pub(super) margin: Rect<f32>,
    pub(super) known: Size<Option<f32>>,
    pub(super) min: Size<Option<f32>>,
    pub(super) max: Size<Option<f32>>,
    /// The known height comes from the aspect ratio, and taller content
    /// makes the box taller.
    pub(super) grows_with_content: bool,
}

impl Frame {
    pub(super) fn new(style: &Rc<BoxStyle>, input: LayoutInput) -> Self {
        let parent = input.parent_size;
        let padding = style.padding.non_negative(parent.width);
        let border = style.border.non_negative(parent.width);
        let inset = padding + border;
        let own = |size: Size<Dimension>| {
            if input.own_sizes == OwnSizes::Content {
                Size::NONE
            } else {
                size.resolve(parent)
            }
        };
        let min = own(style.min_size);
        let max = own(style.max_size);
        let mut size = own(style.size);
        if input.own_sizes == OwnSizes::Limits {
            size.width = None;
        }
        let known = Size {
            width: input
                .known_dimensions
                .width
                .or(size.width)
                .map(|w| clamp_size(w, min.width, max.width, inset.horizontal_axis_sum())),
            height: input
                .known_dimensions
                .height
                .or(size.height)
                .map(|h| clamp_size(h, min.height, max.height, inset.vertical_axis_sum())),
        };
        Self {
            style: Rc::clone(style),
            padding,
            border,
            inset,
            margin: style.margin.resolve(parent.width),
            known,
            min,
            max,
            grows_with_content: false,
        }
    }

    pub(super) fn clamp_width(&self, width: f32) -> f32 {
        let inset = self.inset.horizontal_axis_sum();
        clamp_size(width, self.min.width, self.max.width, inset)
    }

    pub(super) fn clamp_height(&self, height: f32) -> f32 {
        let inset = self.inset.vertical_axis_sum();
        clamp_size(height, self.min.height, self.max.height, inset)
    }

    pub(super) fn width(&self, content: f32) -> f32 {
        let inset = self.inset.horizontal_axis_sum();
        self.clamp_width(self.known.width.unwrap_or(content + inset))
    }

    pub(super) fn height(&self, content: f32) -> f32 {
        self.outer_height(content + self.inset.vertical_axis_sum())
    }

    /// The height of a box whose content, with its edges, is `content` tall.
    pub(super) fn outer_height(&self, content: f32) -> f32 {
        self.clamp_height(match self.known.height {
            Some(height) if self.grows_with_content => height.max(content),
            Some(height) => height,
            None => content,
        })
    }

    /// The size of a box that is only measured and whose content has no say
    /// in it.
    pub(super) fn settled_size(&self, input: LayoutInput) -> Option<Size<f32>> {
        let (Some(width), Some(height)) = (self.known.width, self.known.height) else {
            return None;
        };
        (!input.needs_positions() && !input.collapse && !self.grows_with_content)
            .then_some(Size { width, height })
    }

    /// Whether the height takes measuring the content.
    pub(super) fn needs_content_height(&self) -> bool {
        self.known.height.is_none() || self.grows_with_content
    }

    /// Limits an automatic width by the height limits, through the aspect
    /// ratio.
    pub(super) fn transfer_height_limits(&mut self, parent: Size<Option<f32>>) {
        let widest = self.style.transfer_height_limits(f32::INFINITY, parent);
        let narrowest = self.style.transfer_height_limits(0.0, parent);
        let max = self.max.width.unwrap_or(f32::INFINITY);
        if narrowest > 0.0 {
            self.min.width = Some(self.min.width.unwrap_or(0.0).max(narrowest.min(max)));
        }
        if widest.is_finite() {
            self.max.width = Some(max.min(widest));
        }
    }

    /// Fills in the minimum and maximum heights that are the height of the
    /// content.
    pub(super) fn limit_height_to_content(&mut self, height: f32) {
        if self.style.min_size.height.is_content() {
            self.min.height = Some(height);
        }
        if self.style.max_size.height.is_content() {
            self.max.height = Some(height);
        }
        self.known.height = self.known.height.map(|height| self.clamp_height(height));
    }

    /// `height` within the heights that the minimum and maximum width have
    /// through the aspect `ratio`. A box is never narrower than its edges.
    pub(super) fn limit_height_through_ratio(&self, height: f32, ratio: f32) -> f32 {
        let limit = |width: Option<f32>| {
            width
                .map(|width| width / ratio)
                .filter(|height| height.is_finite())
        };
        let inset = self.inset.horizontal_axis_sum();
        let widest = self.max.width.map(|width| width.max(inset));
        height
            .min(limit(widest).unwrap_or(f32::INFINITY))
            .max(limit(self.min.width).unwrap_or(0.0))
    }

    pub(super) fn inner(&self) -> Size<Option<f32>> {
        Size {
            width: self
                .known
                .width
                .map(|width| width - self.inset.horizontal_axis_sum()),
            height: self
                .known
                .height
                .map(|height| height - self.inset.vertical_axis_sum()),
        }
    }
}
