//! Normal block flow. Adjacent vertical margins keep their largest positive
//! and smallest negative component, including margins shared with a parent.

use super::frame::Frame;
use super::*;
use crate::layout::columns::UsedColumns;
use crate::layout::geometry::Margins;

impl BoxTree {
    pub(super) fn block_layout(
        &mut self,
        id: BoxId,
        frame: &Frame,
        input: LayoutInput,
    ) -> LayoutOutput {
        let children = self.node(id).children.clone();
        let inner = frame.inner();
        let inset = frame.inset;
        let gap = |width: Option<f32>| frame.style.gap.width.resolve(width).unwrap_or(0.0).max(0.0);
        let width = match frame.known.width {
            Some(width) => width,
            None => {
                let mode = input
                    .available_space
                    .width
                    .limited(inset.horizontal_axis_sum());
                let intrinsic = |tree: &mut Self, width| {
                    let mut widest = 0.0_f32;
                    for &child in &children {
                        let node = tree.node(child);
                        if node.is_out_of_flow() || node.is_hidden() {
                            continue;
                        }
                        let margin = node.style.margin.resolve(inner.width);
                        widest = widest.max(
                            tree.intrinsic_width(child, inner, width)
                                + margin.horizontal_axis_sum(),
                        );
                    }
                    match frame.style.columns {
                        Some(columns) => columns.intrinsic(widest, width, gap(inner.width)),
                        None => widest,
                    }
                };
                let natural = match mode {
                    AvailableSpace::Definite(available) => {
                        intrinsic(self, AvailableSpace::MaxContent)
                            .min(available)
                            .max(intrinsic(self, AvailableSpace::MinContent))
                    }
                    intrinsic_mode => intrinsic(self, intrinsic_mode),
                };
                frame.width(natural)
            }
        };
        if input.axis == RequestedAxis::Horizontal {
            return LayoutOutput::from_outer_size(Size { width, height: 0.0 });
        }

        let mut content_width = width - inset.horizontal_axis_sum();
        // Columns are filled and balanced with content that is laid out.
        let mut columns = None;
        if let Some(style) = frame.style.columns {
            let rtl = frame.style.direction == Direction::Rtl;
            let used = style.used(content_width.max(0.0), gap(Some(content_width)), rtl);
            columns = Some(used).filter(|used| used.count > 1);
            content_width = columns.map_or(content_width, |used| used.width);
        }
        let run_mode = if columns.is_some() {
            RunMode::PerformLayout
        } else {
            input.run_mode
        };
        let place = run_mode == RunMode::PerformLayout;
        let parent = Size {
            width: Some(content_width),
            height: inner.height,
        };
        let collapse = input.collapse
            && frame.style.display == Display::Block
            && frame.style.overflow != Overflow::Hidden;
        let collapse_top = collapse && inset.top == 0.0;
        let collapse_bottom = collapse
            && inset.bottom == 0.0
            && frame.known.height.is_none()
            && frame.min.height.unwrap_or(0.0) <= 0.0;
        let mut y = inset.top;
        let mut previous = Margins::default();
        let mut before = Margins::default();
        let mut at_top = true;
        let mut baseline = None;
        let mut candidates = Vec::new();
        for &child in &children {
            let item = self.node(child);
            if item.is_hidden() {
                continue;
            }
            if item.is_out_of_flow() {
                if place {
                    // Right to left, the static position is at the right
                    // content edge (CSS 2.1 §10.3.7).
                    let end = frame.style.direction == Direction::Rtl;
                    candidates.push(Candidate {
                        id: child,
                        origin: Point {
                            x: match (end, columns.is_some()) {
                                (false, _) => inset.left,
                                (true, false) => width - inset.right,
                                (true, true) => inset.left + content_width,
                            },
                            y: y + previous.value(),
                        },
                        end,
                    });
                }
                continue;
            }
            let style = Rc::clone(&item.style);
            let block_fill = !matches!(item.kind, BoxKind::Image(_))
                && style.size.width.is_auto()
                && !style.width_follows_height(parent);
            let margin = style.margin.resolve(parent.width);
            let available_width = content_width - margin.horizontal_axis_sum();
            let mut query = LayoutInput::new(parent);
            query.run_mode = run_mode;
            query.collapse = true;
            query.available_space.width = AvailableSpace::Definite(available_width);
            if block_fill {
                query.known_dimensions.width =
                    Some(style.transfer_height_limits(available_width.max(0.0), parent));
            }
            let mut child_layout = self.compute_child_layout(child, query);
            let start = child_layout.before.with(margin.top);
            let end = child_layout.after.with(margin.bottom);
            let joined = previous.merge(start);
            let share_top = at_top && collapse_top;
            let position_y = if share_top { y } else { y + joined.value() };
            if share_top {
                before = before.merge(joined);
            }
            if let Some(first) = child_layout.baseline {
                baseline.get_or_insert(position_y + first);
            }
            if child_layout.through {
                previous = joined.merge(end);
            } else {
                at_top = false;
                previous = end;
                y = position_y + child_layout.size.height;
            }
            if place {
                let free = available_width - child_layout.size.width;
                let left_auto = style.margin.left.is_auto();
                let right_auto = style.margin.right.is_auto();
                let rtl = frame.style.direction == Direction::Rtl;
                // A box wider than the content box overflows on the end
                // side: its auto margins count as zero (CSS 2.1 §10.3.3).
                let shift = if free < 0.0 {
                    if rtl { free } else { 0.0 }
                } else if left_auto && right_auto {
                    free / 2.0
                } else if left_auto || !right_auto && rtl {
                    free
                } else {
                    0.0
                };
                self.place_child(
                    child,
                    Point {
                        x: inset.left + margin.left + shift,
                        y: position_y,
                    },
                    &mut child_layout,
                    &mut candidates,
                );
            }
        }
        let through = at_top
            && collapse_top
            && inset.bottom == 0.0
            && frame.known.height.unwrap_or(0.0) == 0.0
            && frame.min.height.unwrap_or(0.0) <= 0.0;
        if through {
            before = before.merge(previous);
        }
        let after = if collapse_bottom || through {
            previous
        } else {
            Margins::default()
        };
        if !collapse_bottom && !through {
            y += previous.value();
        }
        if frame.style.columns.is_some() {
            if let Some(columns) = &mut columns {
                let total = y - inset.top;
                let last = self.balance_columns(id, columns, inset.top, total);
                // The margin of the last child makes the box taller only
                // where it would not end up in the next column.
                let end = (last + previous.value()).min(total / f32::from(columns.count));
                y = inset.top + columns.height.max(end);
                baseline = baseline.map(|first| inset.top + columns.position(first - inset.top).y);
                for candidate in &mut candidates {
                    let origin = columns.position(candidate.origin.y - inset.top);
                    candidate.origin.x += origin.x;
                    candidate.origin.y = inset.top + origin.y;
                }
            }
            self.node_mut(id).set_columns(columns);
        }
        let height = frame.outer_height(y + inset.bottom);
        LayoutOutput {
            size: Size { width, height },
            before,
            after,
            through,
            baseline,
            oof_candidates: if input.place() {
                candidates
            } else {
                Vec::new()
            },
        }
    }

    /// Sets the height of the `columns` of box `id`, whose children are laid
    /// out below `head`, `total` points tall together; returns how far the
    /// content reaches in the last one.
    fn balance_columns(
        &mut self,
        id: BoxId,
        columns: &mut UsedColumns,
        head: f32,
        total: f32,
    ) -> f32 {
        let content = id.index() + 1..self.subtree_end(id);
        self.node_mut(id).set_columns(Some(*columns));
        self.set_text_widths(content.clone());
        self.compute_flows_in(content);
        let (height, last) = self.balanced_height(id, *columns, head, total);
        columns.height = height;
        last
    }

    /// The index after the last box inside of box `id`.
    fn subtree_end(&self, id: BoxId) -> usize {
        let first = id.index() + 1;
        let inside = self.nodes.get(first..).unwrap_or(&[]);
        first
            + inside
                .iter()
                .position(|node| node.parent.is_none_or(|parent| parent < id))
                .unwrap_or(inside.len())
    }
}
