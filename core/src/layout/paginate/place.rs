//! Placing the boxes of a page: containers, lines, atomic boxes, flex and
//! grid bands, and hoisted boxes.

use super::columns::Content;
use super::{Cont, Finished, Fragment, FragmentKind, PageTop, Paginator, Step};
use crate::diagnostic::WrapReason;
use crate::layout::box_style::Display;
use crate::layout::flow::{Band, EPSILON, Mode};
use crate::layout::geometry::Margins;
use crate::layout::tree::{BoxId, Break};
use crate::style::Overflow;

impl Paginator<'_> {
    /// Absolutely positioned boxes go with the first fragment of their
    /// containing block.
    pub(super) fn place_hoisted(&mut self, node: BoxId, x: f32, top: f32) {
        let container = self.tree.node(node);
        if container.hoisted().is_empty() {
            return;
        }
        // A page root starts at the top of the content area and has no
        // vertical padding, while its horizontal padding is the page's: its
        // padding box spans the page width but not the page height. `top`
        // and `bottom` insets are measured from the page edges instead, like
        // `left` and `right`.
        let page_height = self
            .tree
            .templates
            .iter()
            .find(|template| template.root == node)
            .map(|template| template.height);
        for &id in container.hoisted() {
            let child = self.tree.node(id);
            if child.is_hidden() {
                continue;
            }
            let y = match page_height {
                Some(_) if child.style.inset.top != crate::layout::box_style::Dimension::Auto => {
                    child.layout.location.y
                }
                Some(height)
                    if child.style.inset.bottom != crate::layout::box_style::Dimension::Auto =>
                {
                    child.layout.location.y + height - container.layout.size.height
                }
                _ => top + child.layout.location.y,
            };
            self.fragments.push(Fragment {
                node: id,
                x: x + child.layout.location.x,
                y,
                height: child.layout.size.height,
                kind: FragmentKind::Positioned,
            });
        }
    }

    /// Places a box (or its continuation) with its border-box left edge at
    /// `x`. `tail` is the space that must stay free below the box if it
    /// finishes on this page: the bottom edges of the ancestors it is the
    /// last child of.
    pub(super) fn place(&mut self, id: BoxId, x: f32, cont: Option<Cont>, tail: f32) -> Step {
        let node = self.tree.node(id);
        let flow = &node.flow;
        let (dx, dy) = flow.offset;
        let x = x + dx;
        if cont.is_none() && node.breaks.avoid_inside && flow.mode != Mode::Atomic {
            let needed = flow.height + tail;
            if !self.fits(needed) {
                if self.fits_next(needed) {
                    self.note(id, WrapReason::KeepTogether);
                    return Step::Wrap;
                }
                // Taller than the space an empty page or column leaves for
                // it: split.
                self.note(id, WrapReason::KeepTogetherTooTall);
            }
        }
        self.shift += dy;
        let step = match &flow.mode {
            Mode::Atomic => self.place_atomic(id, x, tail),
            Mode::Lines => self.place_lines(id, x, cont, tail),
            Mode::Children(children) => self.place_children(id, x, children, cont, tail),
            Mode::Bands(bands) => self.place_bands(id, x, bands, cont, tail),
            Mode::Table(table) => self.place_table(id, x, table, cont, tail),
        };
        self.shift -= dy;
        step
    }

    pub(super) fn place_atomic(&mut self, id: BoxId, x: f32, tail: f32) -> Step {
        let height = self.tree.node(id).flow.height;
        let fits = self.fits(height + tail);
        if !fits {
            if self.can_move() {
                self.note(id, WrapReason::DoesNotFit);
                return Step::Wrap;
            }
            self.note(id, WrapReason::ForcedOversize);
        }
        self.fragments.push(Fragment {
            node: id,
            x,
            y: self.y + self.shift,
            height,
            kind: FragmentKind::Atomic { forced: !fits },
        });
        self.y += height;
        self.placed += 1;
        Step::Done
    }

    fn place_lines(&mut self, id: BoxId, x: f32, cont: Option<Cont>, tail: f32) -> Step {
        let node = self.tree.node(id);
        let Some(leaf) = self.tree.text(id) else {
            return self.place_atomic(id, x, tail);
        };
        let lines = &leaf.lines.lines;
        let (start, fresh) = match cont {
            Some(Cont::Lines { next }) => (next, false),
            _ => (0, true),
        };
        let box_index = self.open_box(id, x, fresh);
        if fresh {
            self.y += node.flow.head;
        }
        let remaining = lines.len().saturating_sub(start);
        let available = self.bottom - self.y;
        let mut fit = 0;
        let mut used = 0.0;
        for line in lines.iter().skip(start) {
            if used + line.height > available + EPSILON {
                break;
            }
            used += line.height;
            fit += 1;
        }
        let own_tail = node.flow.tail;
        let take = if fit == remaining && used + own_tail + tail <= available + EPSILON {
            remaining
        } else {
            let widows = usize::from(node.breaks.widows);
            let orphans = usize::from(node.breaks.orphans);
            let allowed = fit.min(remaining.saturating_sub(widows));
            if allowed >= orphans.max(1) {
                if allowed < fit {
                    self.note(id, WrapReason::WidowsOrphans);
                }
                allowed
            } else if !self.can_move() {
                // Nothing else is on the page: break the rules rather than
                // make no progress.
                self.broken_rules += 1;
                if fit == 0 || fit == remaining {
                    self.note(id, WrapReason::ForcedOversize);
                } else {
                    self.note(id, WrapReason::WidowsOrphans);
                }
                fit.max(1).min(remaining)
            } else {
                let reason = if fit == 0 {
                    WrapReason::DoesNotFit
                } else {
                    WrapReason::WidowsOrphans
                };
                self.note(id, reason);
                return Step::Wrap;
            }
        };
        let end = start + take;
        let height: f32 = lines[start..end].iter().map(|line| line.height).sum();
        self.fragments.push(Fragment {
            node: id,
            x,
            y: self.y + self.shift,
            height,
            kind: FragmentKind::Lines {
                lines: start..end,
                forced: fit == 0,
            },
        });
        self.y += height;
        self.placed += 1;
        if end >= lines.len() {
            self.y += own_tail;
            self.close_box(box_index, true);
            Step::Done
        } else {
            self.close_box(box_index, false);
            Step::Split(Cont::Lines { next: end })
        }
    }

    /// The space before child `index` in the continuous layout.
    pub(super) fn spacing(&self, head: f32, children: &[BoxId], index: usize) -> f32 {
        let child = &self.tree.node(children[index]).layout;
        let previous_bottom = match index.checked_sub(1) {
            Some(previous) => {
                let previous = &self.tree.node(children[previous]).layout;
                previous.location.y + previous.size.height
            }
            None => head,
        };
        child.location.y - previous_bottom
    }

    /// The margin above box `id`, with those of its content that collapse
    /// with it.
    fn leading_margins(&self, id: BoxId) -> Margins {
        let node = self.tree.node(id);
        let margins = Margins::default().with(node.layout.margin.top);
        match &node.flow.mode {
            Mode::Children(children)
                if node.style.display == Display::Block
                    && node.style.overflow != Overflow::Hidden
                    && node.flow.head == 0.0 =>
            {
                children
                    .first()
                    .map_or(margins, |&first| margins.merge(self.leading_margins(first)))
            }
            _ => margins,
        }
    }

    fn place_children(
        &mut self,
        id: BoxId,
        x: f32,
        children: &[BoxId],
        cont: Option<Cont>,
        tail: f32,
    ) -> Step {
        let node = self.tree.node(id);
        let flow = &node.flow;
        let cont = cont.filter(|cont| matches!(cont, Cont::Children { .. }));
        let fresh = cont.is_none();
        let top = self.y + self.shift;
        let box_index = self.open_box(id, x, fresh);
        if fresh {
            self.y += flow.head;
        }
        let head = flow.head;
        let step = match node.columns() {
            Some(&columns) => {
                let content = Content {
                    children,
                    columns,
                    x,
                    head,
                };
                self.place_columns(content, cont, flow.tail + tail)
            }
            None => self.place_flow(x, head, children, cont, flow.tail + tail),
        };
        match step {
            Step::Done => {
                self.y += flow.tail;
                self.close_box(box_index, true);
            }
            Step::Split(_) => self.close_box(box_index, false),
            Step::Wrap => return step,
        }
        if fresh {
            self.place_hoisted(id, x, top);
        }
        step
    }

    /// Places `children` or their continuation one below the other in a box
    /// with its left edge at `x`, whose content starts `head` below its top.
    /// `tail` is the space below the last child, as in [`Self::place`].
    pub(super) fn place_flow(
        &mut self,
        x: f32,
        head: f32,
        children: &[BoxId],
        cont: Option<Cont>,
        tail: f32,
    ) -> Step {
        let (mut index, mut child_cont, fresh) = match cont {
            Some(Cont::Children { index, child }) => (index, child.map(|child| *child), false),
            _ => (0, None, true),
        };
        // Children finished in this call, so a break can move back over
        // `avoid` breaks before them.
        let mut finished: Vec<Finished> = Vec::new();
        loop {
            let Some(&child) = children.get(index) else {
                return Step::Done;
            };
            let child_node = self.tree.node(child);
            let is_last = index + 1 == children.len();
            let child_tail = if is_last { tail } else { 0.0 };
            let child_fresh = child_cont.is_none();
            // Taken before the spacing, so a child that moves on leaves none behind.
            let checkpoint = self.checkpoint();
            if child_fresh {
                if self.placed > self.placed_before && self.forces(child_node.flow.break_before) {
                    self.force_break(child_node.flow.break_before);
                    return Step::Split(Cont::Children { index, child: None });
                }
                let is_after_column = self.page_top == PageTop::ForcedColumn && self.at_page_top();
                self.space(if is_after_column {
                    self.leading_margins(child).value()
                } else {
                    self.spacing(head, children, index)
                });
            }
            let could_move = self.can_move();
            let resume = child_cont.clone();
            let child_x = x + child_node.layout.location.x;
            match self.place(child, child_x, child_cont.take(), child_tail) {
                Step::Done => {
                    finished.push(Finished {
                        index,
                        checkpoint,
                        // Moving the first content of a page gains nothing.
                        movable: child_fresh && could_move,
                    });
                    let next = children.get(index + 1).map(|next| self.tree.node(*next));
                    if let Some(next) = next
                        && let rule = child_node.flow.break_after.join(next.flow.break_before)
                        && self.forces(rule)
                    {
                        self.force_break(rule);
                        return Step::Split(Cont::Children {
                            index: index + 1,
                            child: None,
                        });
                    }
                    index += 1;
                }
                Step::Split(rest) => {
                    return Step::Split(Cont::Children {
                        index,
                        child: Some(Box::new(rest)),
                    });
                }
                Step::Wrap if !child_fresh => {
                    // A continuation that cannot go on keeps its state.
                    self.retreat(checkpoint);
                    return Step::Split(Cont::Children {
                        index,
                        child: resume.map(Box::new),
                    });
                }
                Step::Wrap => {
                    self.retreat(checkpoint);
                    let target = self.move_back(children, &finished, index);
                    if finished.iter().any(|done| done.index < target) || !fresh {
                        return Step::Split(Cont::Children {
                            index: target,
                            child: None,
                        });
                    }
                    return Step::Wrap;
                }
            }
        }
    }

    /// The first child for the next page when child `index` cannot start
    /// on this one: the break moves back over `avoid` breaks (keep with
    /// next, break before avoid) while the child before it can move, and
    /// placement is undone back to there.
    fn move_back(&mut self, children: &[BoxId], finished: &[Finished], index: usize) -> usize {
        let mut target = index;
        while let Some(previous) = finished.iter().rev().find(|done| done.index + 1 == target) {
            let between = self
                .tree
                .node(children[previous.index])
                .flow
                .break_after
                .join(self.tree.node(children[target]).flow.break_before);
            if between != Break::Avoid {
                break;
            }
            if !previous.movable {
                self.broken_rules += 1;
                break;
            }
            target = previous.index;
            self.retreat(previous.checkpoint);
            self.note(children[target], WrapReason::KeepWithNext);
        }
        target
    }

    fn place_bands(
        &mut self,
        id: BoxId,
        x: f32,
        bands: &[Band],
        cont: Option<Cont>,
        tail: f32,
    ) -> Step {
        let flow = &self.tree.node(id).flow;
        let (start, fresh) = match cont {
            Some(Cont::Bands { next }) => (next, false),
            _ => (0, true),
        };
        let top = self.y + self.shift;
        let box_index = self.open_box(id, x, fresh);
        if fresh {
            self.y += flow.head;
        }
        let mut placed_any = false;
        for (index, band) in bands.iter().enumerate().skip(start) {
            let previous_bottom = match index.checked_sub(1).and_then(|i| bands.get(i)) {
                Some(previous) => previous.bottom,
                None => flow.head,
            };
            let before_spacing = self.y;
            self.space(band.top - previous_bottom);
            let height = band.bottom - band.top;
            let needed = if index + 1 == bands.len() {
                height + flow.tail + tail
            } else {
                height
            };
            let fits = self.fits(needed);
            if !fits {
                if self.can_move() {
                    self.note(
                        band.items.first().copied().unwrap_or(id),
                        WrapReason::DoesNotFit,
                    );
                    self.y = before_spacing;
                    if placed_any || !fresh {
                        self.close_box(box_index, false);
                        if fresh {
                            self.place_hoisted(id, x, top);
                        }
                        return Step::Split(Cont::Bands { next: index });
                    }
                    return Step::Wrap;
                }
                self.note(
                    band.items.first().copied().unwrap_or(id),
                    WrapReason::ForcedOversize,
                );
            }
            for &item in &band.items {
                let item_node = self.tree.node(item);
                let (dx, dy) = item_node.flow.offset;
                self.fragments.push(Fragment {
                    node: item,
                    x: x + item_node.layout.location.x + dx,
                    y: self.y + self.shift + dy + (item_node.layout.location.y - band.top),
                    height: item_node.layout.size.height,
                    kind: FragmentKind::Atomic { forced: !fits },
                });
            }
            self.y += height;
            self.placed += 1;
            placed_any = true;
        }
        self.y += flow.tail;
        self.close_box(box_index, true);
        if fresh {
            self.place_hoisted(id, x, top);
        }
        Step::Done
    }
}
