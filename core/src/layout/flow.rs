//! What pagination needs from a sized box: how it fragments, its edges and
//! the break rules that apply before and after it.
//!
//! Fragmentation per formatting context (D-03, v1):
//!
//! | Box                                   | Mode       | Breaks                                  |
//! | ------------------------------------- | ---------- | --------------------------------------- |
//! | Block container, flex column, page    | `Children` | Between children; children fragment     |
//! | Text node                             | `Lines`    | Between lines; widows/orphans           |
//! | Flex row without wrapping             | `Bands`    | Never; one atomic band                  |
//! | Wrapping flex row                     | `Bands`    | Between flex lines (atomic)             |
//! | Grid                                  | `Bands`    | Between rows (atomic); spanning items   |
//! |                                       |            | join rows                               |
//! | Explicit `height`/`max-height`, empty | `Atomic`   | Never; moves or is forced whole         |
//! | Image                                 | `Atomic`   | Never; moves or is forced whole         |
//! | Table                                 | `Table`    | Between body row blocks; header, footer |
//! |                                       |            | and running totals repeat               |
//!
//! Positions come from the continuous layout: the space between two
//! siblings is the difference of their laid-out positions, so collapsed
//! margins, gaps and `justify-content` survive fragmentation unchanged.
//!
//! Bands come from the items' layout order, not from their vertical
//! positions alone: a margin, an alignment or an empty box can put an item
//! below a later item of the same line. A flex line or grid row is a run of
//! consecutive items that ends where the next item wraps back along the
//! main axis; runs are then taken top to bottom and merged where they
//! overlap. So a band holds whole lines or rows, and items keep document
//! order unless the layout itself reorders them (`wrap-reverse`, explicit
//! grid placement).

use super::box_style::{BoxStyle, Display};
use super::table::TableFlow;
use super::tree::{BoxId, BoxKind, BoxNode, BoxTree, Break};
use crate::style::{Direction, FlexDirection, FlexWrap, LengthOrAuto};

/// Positions closer than this (in points) are equal.
pub(super) const EPSILON: f32 = 0.01;

/// A flex line or grid row: its items are painted whole and never split.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Band {
    /// Top and bottom relative to the container's border box.
    pub(super) top: f32,
    pub(super) bottom: f32,
    pub(super) items: Box<[BoxId]>,
}

/// A flex line, grid row or band being collected; items keep their index in
/// layout order.
struct Run {
    top: f32,
    bottom: f32,
    /// The run's last item in layout order.
    last: BoxId,
    items: Vec<(usize, BoxId)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) enum Mode {
    #[default]
    Atomic,
    Lines,
    /// In-flow children sorted by their position.
    Children(Box<[BoxId]>),
    Bands(Box<[Band]>),
    Table(Box<TableFlow>),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Flow {
    pub(super) mode: Mode,
    /// Top border and padding: part of the first fragment only.
    pub(super) head: f32,
    /// Space after the content (bottom padding and border, and any height
    /// beyond the content): part of the last fragment only. Zero for a page
    /// root, which has no bottom edge: the space after its content (the last
    /// child's bottom margin, the rest of the page's minimum height) adjoins
    /// the end of the flow and is truncated like spacing at a break (CSS
    /// Fragmentation 3, §5.2), so it never needs room on a page.
    pub(super) tail: f32,
    pub(super) height: f32,
    /// Break rules at the box's edges, including those its first and last
    /// child propagate (CSS Fragmentation 3, §3.1).
    pub(super) break_before: Break,
    pub(super) break_after: Break,
    /// `position: relative` offset, applied when painting.
    pub(super) offset: (f32, f32),
}

impl BoxTree {
    /// Classifies every box after sizing. Children come after their parents
    /// in the arena, so a reverse pass sees each child before its parent.
    pub(super) fn compute_flows(&mut self) {
        self.compute_flows_in(0..self.nodes.len());
    }

    /// Classifies the boxes of `range`, a whole subtree.
    pub(super) fn compute_flows_in(&mut self, range: std::ops::Range<usize>) {
        for index in range.rev() {
            if index < self.nodes.len() {
                let flow = self.classify(index);
                self.nodes[index].flow = flow;
            }
        }
    }

    fn classify(&self, index: usize) -> Flow {
        let node = &self.nodes[index];
        let layout = &node.layout;
        let head = layout.border.top + layout.padding.top;
        let height = layout.size.height;
        let mut flow = Flow {
            head,
            height,
            break_before: node.breaks.before,
            break_after: node.breaks.after,
            offset: self.relative_offset(index),
            ..Flow::default()
        };
        // Cells of rows that split across pages break like blocks.
        let split_cell = self.is_split_cell(index);
        if node.is_hidden() || (self.is_table_part(index) && !split_cell) {
            return flow;
        }
        // A box as tall as its aspect ratio asks for keeps its shape; one
        // that its content or a minimum made taller breaks like any other,
        // unless its content still sticks out, see below.
        let ratio_height = node
            .style
            .aspect_ratio
            .filter(|_| node.style.size.height.is_auto())
            .map(|ratio| layout.size.width / ratio);
        let keeps_ratio = ratio_height.is_some_and(|natural| (height - natural).abs() <= EPSILON);
        // Limits that are the content's own height never make a box shorter
        // than its content. Those from an aspect ratio count above.
        let limited_height = !node.style.max_size.height.is_auto()
            && !node.style.max_size.height.is_content()
            && !node.style.min_size.height.is_content();
        let definite_height = keeps_ratio || limited_height || !node.style.size.height.is_auto();
        let is_root = node.parent.is_none();
        let content_end = match &node.kind {
            BoxKind::Image(_) | BoxKind::Field(_) => return flow,
            // Nor is a button split.
            BoxKind::Container if node.field().is_some() => return flow,
            BoxKind::Table(_) => {
                let Some(table) = self.table_flow(BoxId::from_index(index)) else {
                    return flow;
                };
                // Breaks before the first and after the last row are
                // breaks of the table, like those of a block's children.
                if let Some(first) = table.header.as_ref().or(table.body.first()) {
                    flow.break_before = flow.break_before.join(first.break_before);
                }
                if let Some(last) = table.footer.as_ref().or(table.body.last()) {
                    flow.break_after = flow.break_after.join(last.break_after);
                }
                // Without body rows, nothing breaks: the table is atomic.
                if table.body.is_empty() {
                    return flow;
                }
                let end = table
                    .footer
                    .as_ref()
                    .or(table.body.last())
                    .or(table.header.as_ref())
                    .map_or(head, |block| block.bottom);
                flow.mode = Mode::Table(Box::new(table));
                end
            }
            BoxKind::Text(leaf_index) => {
                let leaf = self.text_at(*leaf_index);
                if leaf.lines.lines.is_empty() || definite_height {
                    return flow;
                }
                flow.mode = Mode::Lines;
                head + leaf.lines.height
            }
            BoxKind::Container => {
                if definite_height && !is_root {
                    return flow;
                }
                let mut children = self.flow_children(BoxId::from_index(index));
                if children.is_empty() {
                    if !split_cell {
                        return flow;
                    }
                    // An empty cell is only its edges, stretched to the row.
                    flow.mode = Mode::Children(Box::default());
                    flow.tail = layout.padding.bottom + layout.border.bottom;
                    flow.height = head + flow.tail;
                    return flow;
                }
                let vertical_flow = match node.style.display {
                    Display::Flex => matches!(
                        node.style.flex_direction,
                        FlexDirection::Column | FlexDirection::ColumnReverse
                    ),
                    Display::Grid => false,
                    _ => true,
                };
                if vertical_flow {
                    // Reversed and reordered flex columns place items by position.
                    children.sort_by(|a, b| {
                        self.node(*a)
                            .layout
                            .location
                            .y
                            .total_cmp(&self.node(*b).layout.location.y)
                    });
                    let (Some(first), Some(last)) = (children.first(), children.last()) else {
                        return flow;
                    };
                    let (first, last) = (self.node(*first), self.node(*last));
                    let mut edges = (first.flow.break_before, last.flow.break_after);
                    if node.style.columns.is_some() {
                        edges = (edges.0.outside_columns(), edges.1.outside_columns());
                    }
                    flow.break_before = flow.break_before.join(edges.0);
                    flow.break_after = flow.break_after.join(edges.1);
                    let end = match node.columns() {
                        Some(columns) => head + columns.height,
                        None => last.layout.location.y + last.layout.size.height,
                    };
                    flow.mode = Mode::Children(children.into_boxed_slice());
                    end
                } else {
                    let bands = self.bands(&node.style, &children);
                    let end = bands.last().map_or(head, |band| band.bottom);
                    flow.mode = Mode::Bands(bands.into_boxed_slice());
                    end
                }
            }
        };
        // Content that made a box taller than its ratio but still sticks out
        // has reached the maximum width of the box, seen through the ratio.
        if ratio_height.is_some_and(|natural| height > natural)
            && content_end > height + EPSILON
            && !split_cell
            && self.limits_content_through_ratio(node)
        {
            flow.break_before = node.breaks.before;
            flow.break_after = node.breaks.after;
            flow.mode = Mode::default();
            return flow;
        }
        if split_cell {
            // The row stretches its cells; split, a cell ends below its
            // content and the segment of the row stretches it instead.
            flow.tail = layout.padding.bottom + layout.border.bottom;
            flow.height = content_end + flow.tail;
        } else if !is_root {
            flow.tail = (height - content_end).max(0.0);
        }
        flow
    }

    /// Whether the maximum width of `node`, seen through its aspect ratio,
    /// limits the height that its content asks for: that of an item of a
    /// column without a minimum height of its own (CSS Flexbox §4.5).
    fn limits_content_through_ratio(&self, node: &BoxNode) -> bool {
        let in_column = node.parent.is_some_and(|parent| {
            let parent = &self.node(parent).style;
            parent.display == Display::Flex
                && matches!(
                    parent.flex_direction,
                    FlexDirection::Column | FlexDirection::ColumnReverse
                )
        });
        in_column && !node.style.max_size.width.is_auto() && node.style.min_size.height.is_auto()
    }

    /// The visible children of `id` in normal flow, in layout order.
    pub(super) fn flow_children(&self, id: BoxId) -> Vec<BoxId> {
        self.node(id)
            .children
            .iter()
            .copied()
            .filter(|&child| {
                let child = self.node(child);
                !child.is_hidden() && !child.is_out_of_flow()
            })
            .collect()
    }

    /// Rows and cells of tables (generated ones included) are atomic: the
    /// table places them.
    fn is_table_part(&self, index: usize) -> bool {
        let is_table = |id: Option<BoxId>| id.is_some_and(|id| self.node(id).table().is_some());
        let parent = self.nodes[index].parent;
        is_table(parent) || is_table(parent.and_then(|parent| self.node(parent).parent))
    }

    /// Cells of tables whose body rows split across pages (`splitRows`).
    fn is_split_cell(&self, index: usize) -> bool {
        self.nodes[index]
            .parent
            .and_then(|row| self.node(row).parent)
            .and_then(|table| self.node(table).table())
            .is_some_and(|table| table.split_rows)
    }

    /// Groups the items of a flex row or grid (in layout order) into bands
    /// of whole flex lines or grid rows, top to bottom; see the module docs.
    fn bands(&self, style: &BoxStyle, items: &[BoxId]) -> Vec<Band> {
        let is_flex = style.display == Display::Flex;
        let single_line = is_flex && style.flex_wrap == FlexWrap::NoWrap;
        // Right to left, flex rows and grid columns run leftwards (and
        // `row-reverse` rightwards).
        let rtl = style.direction == Direction::Rtl;
        let reversed = if is_flex {
            (style.flex_direction == FlexDirection::RowReverse) != rtl
        } else {
            rtl
        };
        // Lines and rows: runs of consecutive items.
        let mut runs: Vec<Run> = Vec::new();
        for (order, &id) in items.iter().enumerate() {
            let layout = &self.node(id).layout;
            let (top, bottom) = (layout.location.y, layout.location.y + layout.size.height);
            match runs.last_mut() {
                Some(run) if single_line || !self.wraps_back(run.last, id, reversed) => {
                    run.top = run.top.min(top);
                    run.bottom = run.bottom.max(bottom);
                    run.last = id;
                    run.items.push((order, id));
                }
                _ => runs.push(Run {
                    top,
                    bottom,
                    last: id,
                    items: vec![(order, id)],
                }),
            }
        }
        // `wrap-reverse` stacks lines upwards and explicit grid placement
        // can put later rows higher: bands go by position. Runs that overlap
        // (rows joined by a spanning item) form one band.
        runs.sort_by(|a, b| a.top.total_cmp(&b.top));
        let mut bands: Vec<Run> = Vec::new();
        for run in runs {
            match bands.last_mut() {
                Some(band) if run.top < band.bottom - EPSILON => {
                    band.bottom = band.bottom.max(run.bottom);
                    band.items.extend(run.items);
                }
                _ => bands.push(run),
            }
        }
        bands
            .into_iter()
            .map(|mut band| {
                // Items paint in layout order within a band.
                band.items.sort_by_key(|(order, _)| *order);
                Band {
                    top: band.top,
                    bottom: band.bottom,
                    items: band.items.into_iter().map(|(_, id)| id).collect(),
                }
            })
            .collect()
    }

    /// Whether `next` starts a new flex line or grid row after `previous`:
    /// items of a line follow each other along the main axis (leftwards
    /// in a `row-reverse` flex row and right to left), so a margin box that
    /// starts before the previous one ends has wrapped back. Vertical positions cannot tell:
    /// an offset or empty item may sit below a later item of its line.
    fn wraps_back(&self, previous: BoxId, next: BoxId, reversed: bool) -> bool {
        let margin_box = |id: BoxId| {
            let layout = &self.node(id).layout;
            let start = layout.location.x - layout.margin.left;
            let end = layout.location.x + layout.size.width + layout.margin.right;
            (start, end)
        };
        let (previous_start, previous_end) = margin_box(previous);
        let (next_start, next_end) = margin_box(next);
        if reversed {
            next_end > previous_start + EPSILON
        } else {
            next_start < previous_end - EPSILON
        }
    }

    /// `top`/`left` (or `bottom`/`right`) of a relatively positioned box,
    /// against its parent's content box.
    fn relative_offset(&self, index: usize) -> (f32, f32) {
        let node = &self.nodes[index];
        let (Some(inset), Some(parent)) = (node.relative(), node.parent) else {
            return (0.0, 0.0);
        };
        // With both `left` and `right`, the containing block's direction
        // picks the side that wins (CSS 2.2 §9.4.3).
        let rtl = self.node(parent).style.direction == Direction::Rtl;
        let columns = self.node(parent).columns();
        let parent = &self.node(parent).layout;
        let basis_width =
            columns.map_or_else(|| parent.content_box_width(), |columns| columns.width);
        let basis_height = parent.content_box_height();
        let resolve = |side: LengthOrAuto, basis: f32| match side {
            LengthOrAuto::Auto => None,
            LengthOrAuto::Length(length) => {
                let value = length.resolve(basis, node.font_size);
                value.is_finite().then_some(value)
            }
        };
        let [top, right, bottom, left] = *inset;
        let from_left = resolve(left, basis_width);
        let from_right = resolve(right, basis_width).map(|right| -right);
        let dx = if rtl {
            from_right.or(from_left)
        } else {
            from_left.or(from_right)
        }
        .unwrap_or(0.0);
        let dy = resolve(top, basis_height)
            .or_else(|| resolve(bottom, basis_height).map(|bottom| -bottom))
            .unwrap_or(0.0);
        (dx, dy)
    }
}
