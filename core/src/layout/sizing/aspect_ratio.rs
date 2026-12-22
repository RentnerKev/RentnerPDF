//! `aspect-ratio` (CSS Sizing 4 §5): the size of a box that has a preferred
//! ratio and leaves its width, its height or both automatic.
//!
//! The ratio is that of the border box, like every other size. The width
//! sets an automatic height; a height that is given sets an automatic
//! width. Neither gets smaller than the content, unless the box has a
//! minimum of its own or hides its overflow.

use super::*;

impl BoxTree {
    /// Whether the width of box `id` comes from its content and its height
    /// is left automatic: with `w-fit`, or in a grid that is not told to
    /// stretch it.
    fn fits_its_content(&self, id: BoxId) -> bool {
        let node = self.node(id);
        let style = &node.style;
        let parent = node.parent.map(|parent| &self.node(parent).style);
        style.size.height.is_auto()
            && match parent {
                Some(grid) if grid.display == Display::Grid && !node.is_out_of_flow() => {
                    style.stretches_by_default(grid)
                }
                _ => style.size.width.is_content(),
            }
    }

    /// Fills in the dimensions of `frame` that follow from the box's aspect
    /// ratio. Images apply theirs together with their natural size.
    pub(super) fn apply_aspect_ratio(&mut self, id: BoxId, frame: &mut Frame, input: LayoutInput) {
        let Some(ratio) = frame.style.aspect_ratio else {
            return;
        };
        if input.own_sizes != OwnSizes::All || matches!(self.node(id).kind, BoxKind::Image(_)) {
            return;
        }
        let shows_overflow = frame.style.overflow != Overflow::Hidden;
        if let Some(height) = frame.known.height {
            let width = height * ratio;
            if frame.known.width.is_none() && width.is_finite() {
                let content = if shows_overflow && frame.style.min_size.width.is_auto() {
                    let query = LayoutInput {
                        own_sizes: OwnSizes::Content,
                        ..LayoutInput::intrinsic(input.parent_size, AvailableSpace::MinContent)
                    };
                    let content = self.compute_child_layout(id, query).size.width;
                    if self.fits_its_content(id) {
                        // The maximum height limits the width of such a box,
                        // but not that of boxes which are stretched or have
                        // a height of their own.
                        let limit = f32::INFINITY;
                        content.min(frame.style.transfer_height_limits(limit, input.parent_size))
                    } else {
                        content
                    }
                } else {
                    0.0
                };
                frame.known.width = Some(frame.clamp_width(width.max(content)));
            }
            return;
        }
        if frame.known.width.is_none() {
            frame.transfer_height_limits(input.parent_size);
        }
        if input.axis == RequestedAxis::Horizontal {
            return;
        }
        let width = match frame.known.width {
            Some(width) => width,
            None => {
                let query = LayoutInput {
                    run_mode: RunMode::ComputeSize,
                    axis: RequestedAxis::Horizontal,
                    ..input
                };
                self.compute_child_layout(id, query).size.width
            }
        };
        let height = width / ratio;
        if height.is_finite() {
            frame.known = Size {
                width: Some(width),
                height: Some(frame.clamp_height(height)),
            };
            frame.grows_with_content = shows_overflow && frame.style.min_size.height.is_auto();
        }
    }
}
