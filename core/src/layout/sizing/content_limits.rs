//! Minimum and maximum sizes that depend on the content (`min-w-fit`,
//! `max-w-max`, `max-h-min`; CSS Sizing 3 §5.1).
//!
//! The content is measured without the box's own size properties, so such a
//! limit never depends on itself. On the vertical axis, all three keywords
//! are the height of the content.

use super::*;

impl BoxTree {
    /// Fills in the minimum and maximum widths of `frame` that depend on
    /// the content of box `id`; for an image also the heights, which follow
    /// from its natural size.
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
            let own = style.size.resolve(input.parent_size);
            let given = Size {
                width: input.known_dimensions.width.or(own.width),
                height: input.known_dimensions.height.or(own.height),
            };
            let inset = (
                frame.inset.horizontal_axis_sum(),
                frame.inset.vertical_axis_sum(),
            );
            let content = image.content_size(&style, given, inset);
            for (limits, size) in [
                (&mut frame.min, style.min_size),
                (&mut frame.max, style.max_size),
            ] {
                if size.width.is_content() {
                    limits.width = Some(content.width);
                }
                if size.height.is_content() {
                    limits.height = Some(content.height);
                }
            }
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
        let mut measure = |width| {
            let query = LayoutInput {
                own_sizes: OwnSizes::Content,
                ..LayoutInput::intrinsic(input.parent_size, width)
            };
            self.compute_child_layout(id, query).size.width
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

    /// Fills in the minimum and maximum heights of `frame` that are the
    /// height of the content of box `id`. That height does not depend on
    /// the known one, so asking again with another height costs nothing.
    pub(super) fn resolve_content_heights(
        &mut self,
        id: BoxId,
        frame: &mut Frame,
        input: LayoutInput,
    ) {
        let (min, max) = (frame.style.min_size.height, frame.style.max_size.height);
        if !(min.is_content() || max.is_content())
            || input.own_sizes == OwnSizes::Content
            || matches!(self.node(id).kind, BoxKind::Image(_))
        {
            return;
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
        let query = LayoutInput {
            known_dimensions: Size {
                width: Some(width),
                height: None,
            },
            own_sizes: OwnSizes::Content,
            ..measured
        };
        let height = self.compute_child_layout(id, query).size.height;
        if min.is_content() {
            frame.min.height = Some(height);
        }
        if max.is_content() {
            frame.max.height = Some(height);
        }
        frame.known.height = frame.known.height.map(|height| frame.clamp_height(height));
    }
}
