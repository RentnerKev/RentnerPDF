//! Minimum and maximum sizes that depend on the content (`min-w-fit`,
//! `max-w-max`, `max-h-min`; CSS Sizing 3 §5.1).
//!
//! The content is measured without the box's own size properties, so such a
//! limit never depends on itself. On the vertical axis, all three keywords
//! are the height of the content, or the one that an aspect ratio gives.

use super::frame::Frame;
use super::*;
use crate::layout::image::ImageLeaf;

/// Padding and borders together, across and down.
fn edges(frame: &Frame) -> (f32, f32) {
    (
        frame.inset.horizontal_axis_sum(),
        frame.inset.vertical_axis_sum(),
    )
}

fn image_width(image: &ImageLeaf, frame: &Frame, height: Option<f32>) -> f32 {
    let limits = (frame.min.height, frame.max.height);
    image.content_width(&frame.style, height, limits, edges(frame))
}

impl BoxTree {
    /// Fills in the minimum and maximum widths of `frame` that depend on
    /// the content of box `id`.
    pub(super) fn resolve_content_widths(
        &mut self,
        id: BoxId,
        frame: &mut Frame,
        input: LayoutInput,
    ) {
        if input.own_sizes == OwnSizes::Content {
            return;
        }
        let style = Rc::clone(&frame.style);
        if let BoxKind::Image(image) = &self.node(id).kind {
            // A height that was worked out from the width has no say in it.
            let known = input.known_dimensions;
            let height = style.size.height.resolve(input.parent_size.height);
            let height = height.or(known.height.filter(|_| known.width.is_none()));
            let width = image_width(image, frame, height);
            if style.min_size.width.is_content() {
                frame.min.width = Some(width);
            }
            if style.max_size.width.is_content() {
                frame.max.width = Some(width);
            }
            frame.known.width = frame.known.width.map(|width| frame.clamp_width(width));
            return;
        }
        let space = match input.available_space.width {
            AvailableSpace::Definite(space) => {
                let margin = frame.margin.horizontal_axis_sum();
                let parent = input.parent_size.width.unwrap_or(f32::INFINITY);
                AvailableSpace::Definite(space.min(parent - margin).max(0.0))
            }
            mode => mode,
        };
        // With an aspect ratio, the width of the content follows from the
        // height of the box, if that is known before the width.
        let height = frame.known.height.filter(|_| {
            input.known_dimensions.width.is_none()
                || style
                    .size
                    .height
                    .resolve(input.parent_size.height)
                    .is_some()
        });
        let transferred = style
            .aspect_ratio
            .zip(height)
            .map(|(ratio, height)| height * ratio)
            .filter(|width| width.is_finite());
        let mut measure = |width| {
            if let Some(width) = transferred {
                return width;
            }
            let query = LayoutInput {
                own_sizes: OwnSizes::Content,
                ..LayoutInput::intrinsic(input.parent_size, width)
            };
            let width = self.compute_child_layout(id, query).size.width;
            style.limit_through_ratio(width, input.parent_size)
        };
        let mut resolve = |width| match width {
            Dimension::MinContent => Some(measure(AvailableSpace::MinContent)),
            Dimension::MaxContent => Some(measure(AvailableSpace::MaxContent)),
            Dimension::FitContent => Some(match space {
                AvailableSpace::Definite(space) => measure(AvailableSpace::MaxContent)
                    .min(space)
                    .max(measure(AvailableSpace::MinContent)),
                mode => measure(mode),
            }),
            Dimension::Auto | Dimension::Length { .. } => None,
        };
        if let Some(width) = resolve(style.min_size.width) {
            frame.min.width = Some(width);
        }
        if let Some(width) = resolve(style.max_size.width) {
            frame.max.width = Some(width);
        }
        if frame.known.width.is_none()
            && input.own_sizes == OwnSizes::All
            && style.has_fitting_limits()
            && style.size.width != Dimension::FitContent
        {
            frame.known.width = resolve(style.size.width);
        }
        frame.known.width = frame.known.width.map(|width| frame.clamp_width(width));
    }

    /// Fills in the minimum and maximum heights of `frame` that depend on
    /// the content of box `id`. That height does not depend on the known
    /// one, so asking again with another height costs nothing.
    pub(super) fn resolve_content_heights(
        &mut self,
        id: BoxId,
        frame: &mut Frame,
        input: LayoutInput,
    ) {
        if !frame.style.limits_height_to_content() || input.own_sizes == OwnSizes::Content {
            return;
        }
        let height = self.content_height(id, frame, input);
        frame.limit_height_to_content(height);
    }

    fn content_height(&mut self, id: BoxId, frame: &Frame, input: LayoutInput) -> f32 {
        if let BoxKind::Image(image) = &self.node(id).kind {
            let width = input.known_dimensions.width.or(frame.known.width);
            let width = width.unwrap_or_else(|| image_width(image, frame, None));
            return image.content_height(&frame.style, frame.clamp_width(width), edges(frame));
        }
        let measured = LayoutInput {
            run_mode: RunMode::ComputeSize,
            collapse: false,
            ..input
        };
        let width = frame.known.width.unwrap_or_else(|| {
            let query = LayoutInput {
                axis: RequestedAxis::Horizontal,
                ..measured
            };
            self.compute_child_layout(id, query).size.width
        });
        // With an aspect ratio, that height follows from the width, however
        // tall the content is.
        if let Some(ratio) = frame.style.aspect_ratio {
            let height = frame.clamp_width(width) / ratio;
            if height.is_finite() {
                return height;
            }
        }
        let query = LayoutInput {
            known_dimensions: Size {
                width: Some(width),
                height: None,
            },
            own_sizes: OwnSizes::Content,
            ..measured
        };
        self.compute_child_layout(id, query).size.height
    }
}
