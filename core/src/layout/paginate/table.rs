//! Placing tables (Spike A's table context, D-03).
//!
//! On every page a table occupies, it shows (with the row gap between):
//!
//! 1. its header rows: on the first page, and on every further page unless
//!    `repeatHeader` is `false`;
//! 2. on further pages with running totals, the brought-forward row with
//!    the sums of all body rows on earlier pages;
//! 3. as many body row blocks as fit, at least one (forced with a
//!    `ForcedOversize` diagnostic when it is taller than the page);
//! 4. where the table continues, the carried-forward row with the sums so
//!    far and the footer rows (unless `repeatFooter` is `false`); after
//!    the last block, the footer rows.
//!
//! The space for item 4 is reserved while body blocks are placed, so the
//! last block of a page is always followed by its totals and footer. A
//! table that cannot start with its header, one body block and that
//! reserve moves to the next page (`DoesNotFit`). Where the rest of the
//! table fits with its footer and bottom edges and no forced break
//! separates its blocks, it ends on the page and needs no reserve: the
//! carried-forward row and the repeated footer can take more room than the
//! last body rows, and a table that fits must not break. A break between
//! blocks moves back over `break-after-avoid` / `break-before-avoid` rows
//! (`KeepWithNext`), and `break-before-page` / `break-after-page` rows
//! force one.
//!
//! In a `splitRows` table, a body row of its own that does not fit splits
//! instead: its cells are placed side by side, each breaking like a block,
//! and the row continues on the next page below the header and the
//! brought-forward row. Every part of the row ends where its tallest cell
//! does, at the page's limit where the row continues, and stretches its
//! cells to that height; the row's top padding and border open its first
//! part, its bottom ones close its last. Vertical alignment applies only
//! to whole rows.

use std::collections::HashMap;
use std::ops::Range;

use super::{Checkpoint, Cont, Fragment, FragmentKind, Paginator, Step, WrapReason};
use crate::layout::flow::{EPSILON, Mode};
use crate::layout::table::{PlacedRow, RowBlock, TableBox, TableFlow, TableRow};
use crate::layout::tree::{BoxId, BoxTree, Break};

/// Where a cell of a row split across pages continues.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum CellState {
    /// Nothing of the cell is placed yet.
    Fresh,
    /// The cell's content continues here.
    Open(Cont),
    /// The cell's content ended; its box goes on with the row.
    Finished,
}

/// How a row split across pages went on the current page.
enum RowStep {
    Done,
    /// The row continues with these cells.
    Split(Box<[CellState]>),
    /// Nothing of a fresh row fits.
    Wrap,
}

/// A body block placed on the current page, to move back to.
struct Placed {
    index: usize,
    /// State before the block and the gap above it.
    checkpoint: Checkpoint,
    /// The running sums before a block that can be moved to the next page.
    sums: Option<Box<[i128]>>,
}

impl Paginator<'_> {
    pub(super) fn place_table(
        &mut self,
        id: BoxId,
        x: f32,
        table: &TableFlow,
        cont: Option<Cont>,
        tail: f32,
    ) -> Step {
        let tree = self.tree;
        let node = tree.node(id);
        let Some(structure) = node.table() else {
            return self.place_atomic(id, x, tail);
        };
        let flow = &node.flow;
        let (start, mut sums, fresh, mut resume) = match cont {
            Some(Cont::Table { next, sums, row }) => (next, sums, false, row),
            _ => (
                0,
                if structure.totals.is_some() {
                    vec![0; structure.columns.len()].into_boxed_slice()
                } else {
                    Box::default()
                },
                true,
                None,
            ),
        };
        let gap = table.gap;
        let [seam_above, seam_below] = table.seams;
        let header = table
            .header
            .as_ref()
            .filter(|_| fresh || table.repeat_header);
        let brought = if fresh {
            None
        } else {
            table.totals.map(|(_, brought)| brought)
        };
        let repeated_footer = table.footer.as_ref().filter(|_| table.repeat_footer);
        // What follows the last body block of a page: the carried-forward
        // row and the repeated footer where the table continues, the footer
        // and the bottom edges where it ends.
        let after_continue = table.totals.map_or(0.0, |(carried, _)| gap + carried)
            + repeated_footer.map_or(0.0, |footer| gap + footer.height())
            + seam_below;
        let after_end = table
            .footer
            .as_ref()
            .map_or(0.0, |footer| gap + footer.height())
            + flow.tail
            + tail;
        let head = if fresh { flow.head } else { seam_above };
        let leading = [header.map(RowBlock::height), brought]
            .into_iter()
            .flatten()
            .map(|height| height + gap)
            .sum::<f32>();
        let page_empty = !self.can_move();
        // The most a body block followed by `after` takes of a page it
        // starts: the table starts there with its top edges and header
        // when the block is its first, else repeats its header and the
        // brought-forward row above it.
        let page = if self.has_taller_columns {
            self.page_height
        } else {
            self.bottom - self.top
        };
        let started = flow.head
            + table
                .header
                .as_ref()
                .map_or(0.0, |header| header.height() + gap);
        let repeated = [
            table
                .header
                .as_ref()
                .filter(|_| table.repeat_header)
                .map(RowBlock::height),
            table.totals.map(|(_, brought)| brought),
        ]
        .into_iter()
        .flatten()
        .map(|height| height + gap)
        .sum::<f32>()
            + seam_above;
        let room =
            |index: usize, after: f32| page - if index == 0 { started } else { repeated } - after;

        // Tables without body rows are atomic (`flow`).
        let Some(first) = table.body.get(start) else {
            return self.place_atomic(id, x, tail);
        };
        let after_first = if start + 1 < table.body.len() {
            after_continue
        } else {
            after_end
        };
        // A row that splits needs room for its first part only.
        let first_height = if self.splits(structure, first, room(start, after_first)) {
            0.0
        } else {
            first.height()
        };
        if !page_empty
            && !self.fits(head + leading + first_height + after_first)
            && !self.rest_fits(table, start, head + leading, after_end)
        {
            self.note(block_row(structure, first, id), WrapReason::DoesNotFit);
            return Step::Wrap;
        }

        let start_checkpoint = self.checkpoint();
        let top = self.y + self.shift;
        let box_index = self.open_box(id, x, fresh);
        self.y += head;
        if let Some(header) = header {
            self.place_rows(structure, header, x, false);
            self.y += gap;
        }
        if let (Some(_), Some(totals)) = (brought, &structure.totals) {
            self.place_totals(totals.brought.id, x, &sums);
            self.y += gap;
        }

        let mut placed: Vec<Placed> = Vec::new();
        let mut index = start;
        // Set once the rest of the table fits on this page; every later
        // block fits then as well.
        let mut ends_here = false;
        let split = loop {
            let Some(block) = table.body.get(index) else {
                break None;
            };
            let gap_before = if placed.is_empty() { 0.0 } else { gap };
            if !placed.is_empty()
                && let Some(previous) = index.checked_sub(1).and_then(|i| table.body.get(i))
                && let rule = previous.break_after.join(block.break_before)
                && self.forces(rule)
            {
                self.force_break(rule);
                break Some((index, None));
            }
            let last = index + 1 == table.body.len();
            let after = if last { after_end } else { after_continue };
            let fits = self.fits(gap_before + block.height() + after);
            ends_here = ends_here
                || (!fits && !last && self.rest_fits(table, index, gap_before, after_end));
            let fits = fits || ends_here;
            // Rolling back to this block requires crossing its outgoing
            // boundary. The first block stays so the page makes progress.
            let snapshot_sums = !sums.is_empty()
                && !placed.is_empty()
                && table
                    .body
                    .get(index + 1)
                    .is_some_and(|next| block.break_after.join(next.break_before) == Break::Avoid);
            let cells = resume.take();
            if cells.is_some() || (!fits && self.splits(structure, block, room(index, after))) {
                let checkpoint = self.checkpoint();
                let continued = cells.is_some();
                let row = block_row(structure, block, id);
                if !continued && self.tree.node(row).breaks.avoid_inside {
                    self.note(row, WrapReason::KeepTogetherTooTall);
                }
                // Below the row: what follows it where the table continues
                // and, after the last row, where the table ends.
                let reserve = if last {
                    after_continue.max(after_end)
                } else {
                    after_continue
                };
                self.y += gap_before;
                let limit = self.bottom - reserve;
                match self.place_split_row(structure, block, x, cells, limit) {
                    RowStep::Wrap => self.retreat(checkpoint),
                    step => {
                        placed.push(Placed {
                            index,
                            checkpoint,
                            sums: snapshot_sums.then(|| sums.clone()),
                        });
                        if !continued && !sums.is_empty() {
                            add_sums(self.tree, structure, block, &mut sums);
                        }
                        if let RowStep::Split(cells) = step {
                            break Some((index, Some(cells)));
                        }
                        index += 1;
                        continue;
                    }
                }
                if placed.is_empty() && !page_empty {
                    // Not even part of the first row fits.
                    self.retreat(start_checkpoint);
                    self.note(row, WrapReason::DoesNotFit);
                    return Step::Wrap;
                }
            }
            if !fits {
                let row = block_row(structure, block, id);
                if let Some((target, restored)) =
                    self.break_before(structure, table, &mut placed, index, row)
                {
                    if let Some(restored) = restored {
                        sums = restored;
                    }
                    break Some((target, None));
                }
                // The first block of the page is placed anyway.
                self.note(row, WrapReason::ForcedOversize);
            }
            placed.push(Placed {
                index,
                checkpoint: self.checkpoint(),
                sums: snapshot_sums.then(|| sums.clone()),
            });
            self.y += gap_before;
            self.place_rows(structure, block, x, !fits);
            if !sums.is_empty() {
                add_sums(self.tree, structure, block, &mut sums);
            }
            self.placed += 1;
            index += 1;
        };

        let step = match split {
            None => {
                if let Some(footer) = &table.footer {
                    self.y += gap;
                    self.place_rows(structure, footer, x, false);
                }
                self.y += flow.tail;
                self.close_box(box_index, true);
                self.place_table_lines(structure, table, box_index, start..index);
                Step::Done
            }
            Some((next, row)) => {
                if let Some(totals) = &structure.totals {
                    self.y += gap;
                    self.place_totals(totals.carried.id, x, &sums);
                }
                if let Some(footer) = repeated_footer {
                    self.y += gap;
                    self.place_rows(structure, footer, x, false);
                }
                self.y += seam_below;
                self.close_box(box_index, false);
                let end = next + usize::from(row.is_some());
                self.place_table_lines(structure, table, box_index, start..end);
                Step::Split(Cont::Table { next, sums, row })
            }
        };
        // Absolutely positioned boxes whose containing block is the table
        // go with its first fragment, like those of other boxes.
        if fresh {
            self.place_hoisted(id, x, top);
        }
        step
    }

    /// Places the lines of a table with collapsed borders around the rows
    /// placed since its box, the fragment `table_box`. These are the
    /// `blocks` of its body and those that repeat.
    fn place_table_lines(
        &mut self,
        structure: &TableBox,
        table: &TableFlow,
        table_box: usize,
        blocks: Range<usize>,
    ) {
        if structure.borders.is_none() {
            return;
        }
        let Some((whole, placed)) = self
            .fragments
            .get(table_box..)
            .and_then(<[Fragment]>::split_first)
        else {
            return;
        };
        let is_row = |fragment: &&Fragment| {
            self.tree.node(fragment.node).parent == Some(whole.node)
                && matches!(
                    fragment.kind,
                    FragmentKind::Box { .. } | FragmentKind::Totals { .. }
                )
        };
        // Rows with an opacity or a transform come after others of their
        // block, so the order of the fragments is not that of the rows.
        let placed: HashMap<BoxId, &Fragment> = placed
            .iter()
            .filter(is_row)
            .map(|fragment| (fragment.node, fragment))
            .collect();
        let section =
            |block: &Option<RowBlock>| block.as_ref().map_or(0..0, |block| block.rows.clone());
        let blocks = table.body.get(blocks).unwrap_or(&[]);
        let body = match (blocks.first(), blocks.last()) {
            (Some(first), Some(last)) => first.rows.start..last.rows.end,
            _ => 0..0,
        };
        let [carried, brought] = structure.generated_rows();
        let rows = section(&table.header)
            .chain(brought)
            .chain(body)
            .chain(carried)
            .chain(section(&table.footer));
        // Hidden rows have no fragment.
        let rows = rows.filter_map(|row| {
            let fragment = placed.get(&structure.row_box(row)?)?;
            let (first, last) = match fragment.kind {
                FragmentKind::Box { first, last } => (first, last),
                _ => (true, true),
            };
            let top = fragment.y - whole.y;
            Some(PlacedRow {
                row,
                top,
                bottom: top + fragment.height,
                first,
                last,
            })
        });
        let lines = Fragment {
            kind: FragmentKind::TableLines(rows.collect()),
            ..whole.clone()
        };
        self.fragments.push(lines);
    }

    /// Where the page breaks when body block `index` does not fit: before
    /// it, or before earlier blocks of this page that `avoid` breaks join
    /// to it, undoing their placement; `None` if no block was placed on
    /// this page yet.
    fn break_before(
        &mut self,
        structure: &TableBox,
        table: &TableFlow,
        placed: &mut [Placed],
        index: usize,
        row: BoxId,
    ) -> Option<(usize, Option<Box<[i128]>>)> {
        let first = placed.first()?.index;
        self.note(row, WrapReason::DoesNotFit);
        let mut target = index;
        while target > first {
            let (Some(previous), Some(block)) = (
                target
                    .checked_sub(1)
                    .and_then(|before| table.body.get(before)),
                table.body.get(target),
            ) else {
                break;
            };
            if previous.break_after.join(block.break_before) != Break::Avoid {
                break;
            }
            if target == first + 1 {
                // The first block of the page stays, so the page makes
                // progress.
                self.broken_rules += 1;
                break;
            }
            target -= 1;
            self.note(
                block_row(structure, previous, row),
                WrapReason::KeepWithNext,
            );
        }
        let restored = placed
            .iter_mut()
            .find(|done| done.index == target)
            .and_then(|done| {
                self.retreat(done.checkpoint);
                done.sums.take()
            });
        Some((target, restored))
    }

    /// Whether body blocks `from..` fit below the current position with
    /// `above` before the first of them and `after_end` (the footer and the
    /// bottom edges) after the last, and no forced break separates them:
    /// the table then ends on this page.
    fn rest_fits(&self, table: &TableFlow, from: usize, above: f32, after_end: f32) -> bool {
        let rest = table.body.get(from..).unwrap_or(&[]);
        let mut height = above + after_end;
        let mut previous: Option<&RowBlock> = None;
        for block in rest {
            if let Some(previous) = previous {
                if self.would_force(previous.break_after.join(block.break_before)) {
                    return false;
                }
                height += table.gap;
            }
            height += block.height();
            // Stops at the first block below the page, so a long table
            // costs only the blocks that fit.
            if !self.fits(height) {
                return false;
            }
            previous = Some(block);
        }
        self.fits(height)
    }

    /// Whether body block `block` splits across pages when it does not
    /// fit: a single row of a `splitRows` table, unless
    /// `break-inside-avoid` keeps it whole and it fits in the `room` a
    /// page it starts leaves it.
    fn splits(&self, structure: &TableBox, block: &RowBlock, room: f32) -> bool {
        if !structure.split_rows || block.rows.len() != 1 {
            return false;
        }
        structure.rows.get(block.rows.start).is_some_and(|row| {
            !self.tree.node(row.id).breaks.avoid_inside || block.height() > room + EPSILON
        })
    }

    /// Places body block `block`, a single row, or its rest (`cells`) at
    /// the current position: its cells side by side, each breaking like a
    /// block above `limit`. This part of the row ends below the tallest
    /// cell and the row's bottom edges if every cell ends, else at
    /// `limit`; its cells stretch to its content.
    fn place_split_row(
        &mut self,
        structure: &TableBox,
        block: &RowBlock,
        x: f32,
        cells: Option<Box<[CellState]>>,
        limit: f32,
    ) -> RowStep {
        let tree = self.tree;
        let Some(row) = structure.rows.get(block.rows.start) else {
            return RowStep::Done;
        };
        let row_cells = structure.row_cells(row);
        let first = cells.is_none();
        let mut states = cells.map_or_else(
            || vec![CellState::Fresh; row_cells.len()],
            <[CellState]>::into_vec,
        );
        let row_layout = &tree.node(row.id).layout;
        let row_x = x + row_layout.location.x;
        // The row's top padding and border belong to its first part, the
        // bottom ones to its last: a cell that ends leaves room for them.
        let bottom_inset = row_layout.padding.bottom + row_layout.border.bottom;
        let top = self.y;
        let row_fragment = self.fragments.len();
        self.fragments.push(Fragment {
            node: row.id,
            x: row_x,
            y: top + self.shift,
            height: 0.0,
            kind: FragmentKind::Box { first, last: false },
        });
        let bottom = std::mem::replace(&mut self.bottom, limit);
        // Every cell starts with the page as the row found it.
        let before = self.placed;
        let mut progress = 0;
        let mut continues = false;
        let mut end = top;
        // The cells' box fragments on this page and their tops.
        let mut boxes: Vec<(usize, f32)> = Vec::new();
        for (cell, state) in row_cells.iter().zip(states.iter_mut()) {
            let node = tree.node(cell.id);
            if node.is_hidden() {
                *state = CellState::Finished;
                continue;
            }
            let (dx, dy) = node.flow.offset;
            let cell_x = row_x + node.layout.location.x;
            // Cells sit below the row's top edges (their offset in it).
            let cell_top = top + if first { node.layout.location.y } else { 0.0 };
            let edges = |first: bool, shift: f32| Fragment {
                node: cell.id,
                x: cell_x + dx,
                y: cell_top + shift + dy,
                height: 0.0,
                kind: FragmentKind::Box { first, last: false },
            };
            self.y = cell_top;
            self.placed = before;
            let start = self.fragments.len();
            let fresh = *state == CellState::Fresh;
            let cont = match std::mem::replace(state, CellState::Finished) {
                CellState::Finished => {
                    // The content ended on an earlier page; the box goes on.
                    self.fragments.push(edges(false, self.shift));
                    boxes.push((start, cell_top));
                    continue;
                }
                CellState::Fresh => None,
                CellState::Open(cont) => Some(cont),
            };
            match self.place(cell.id, cell_x, cont, bottom_inset) {
                Step::Done => {}
                Step::Split(rest) => {
                    *state = CellState::Open(rest);
                    continues = true;
                }
                Step::Wrap => {
                    // Nothing of the content fits: the cell's box starts
                    // here, its content on the next page.
                    self.fragments.truncate(start);
                    self.y = cell_top;
                    self.placed = before;
                    continues = true;
                    *state = match &node.flow.mode {
                        Mode::Children(_) => CellState::Open(Cont::Children {
                            index: 0,
                            child: None,
                        }),
                        Mode::Bands(_) => CellState::Open(Cont::Bands { next: 0 }),
                        _ => CellState::Fresh,
                    };
                    if matches!(state, CellState::Open(_)) {
                        self.fragments.push(edges(fresh, self.shift));
                        if fresh {
                            self.place_hoisted(cell.id, cell_x + dx, cell_top + self.shift + dy);
                        }
                    }
                }
            }
            if self.fragments.get(start).is_some_and(|fragment| {
                fragment.node == cell.id && matches!(fragment.kind, FragmentKind::Box { .. })
            }) {
                boxes.push((start, cell_top));
            }
            end = end.max(self.y);
            progress += self.placed - before;
        }
        self.bottom = bottom;
        self.placed = before + progress;
        // A fresh row splits only when content of it fits; one with none
        // (or only empty cells) moves on whole.
        if first && progress == 0 {
            self.fragments.truncate(row_fragment);
            self.y = top;
            return RowStep::Wrap;
        }
        if continues {
            end = end.max(limit);
        }
        // The cells end with the row's content; where the row ends, its
        // bottom edges follow.
        let row_end = if continues { end } else { end + bottom_inset };
        let parts = std::iter::once((row_fragment, top, row_end))
            .chain(boxes.into_iter().map(|(index, from)| (index, from, end)));
        for (index, from, to) in parts {
            if let Some(fragment) = self.fragments.get_mut(index) {
                fragment.height = (to - from).max(0.0);
                if let FragmentKind::Box { last, .. } = &mut fragment.kind {
                    *last = !continues;
                }
            }
        }
        self.y = row_end;
        if continues {
            RowStep::Split(states.into_boxed_slice())
        } else {
            RowStep::Done
        }
    }

    /// Places the rows of `block` at the current position: the rows'
    /// backgrounds and borders first, then their cells, so a cell spanning
    /// rows paints over the rows below its first. A row with an opacity or
    /// a transform comes with its cells, which are painted in its group.
    fn place_rows(&mut self, structure: &TableBox, block: &RowBlock, x: f32, forced: bool) {
        let rows = structure.rows.get(block.rows.clone()).unwrap_or(&[]);
        // Header and footer rows overflow a page that a forced block filled.
        let overflows = !self.fits(block.height());
        if overflows
            && !forced
            && let Some(row) = rows.first()
        {
            self.note(row.id, WrapReason::ForcedOversize);
        }
        let forced = forced || overflows;
        let top = self.y + self.shift - block.top;
        let row_box = |row: &TableRow| {
            let layout = &self.tree.node(row.id).layout;
            Fragment {
                node: row.id,
                x: x + layout.location.x,
                y: top + layout.location.y,
                height: layout.size.height,
                kind: FragmentKind::Box {
                    first: true,
                    last: true,
                },
            }
        };
        for row in rows {
            let row_node = self.tree.node(row.id);
            if !row_node.is_hidden() && !row_node.is_group() {
                self.fragments.push(row_box(row));
            }
        }
        for row in rows {
            let row_node = self.tree.node(row.id);
            if row_node.is_hidden() {
                continue;
            }
            if row_node.is_group() {
                self.fragments.push(row_box(row));
            }
            let row_x = x + row_node.layout.location.x;
            let row_y = top + row_node.layout.location.y;
            for cell in structure.row_cells(row) {
                let cell_node = self.tree.node(cell.id);
                if cell_node.is_hidden() {
                    continue;
                }
                let (dx, dy) = cell_node.flow.offset;
                let layout = &cell_node.layout;
                self.fragments.push(Fragment {
                    node: cell.id,
                    x: row_x + layout.location.x + dx,
                    y: row_y + layout.location.y + dy,
                    height: layout.size.height,
                    kind: FragmentKind::Atomic { forced },
                });
            }
        }
        self.y += block.height();
    }

    /// Places a generated running-total row showing `sums`.
    fn place_totals(&mut self, row: BoxId, x: f32, sums: &[i128]) {
        let layout = &self.tree.node(row).layout;
        if !self.fits(layout.size.height) {
            self.note(row, WrapReason::ForcedOversize);
        }
        self.fragments.push(Fragment {
            node: row,
            x: x + layout.location.x,
            y: self.y + self.shift,
            height: layout.size.height,
            kind: FragmentKind::Totals {
                sums: sums.into(),
                texts: 0..0,
            },
        });
        self.y += layout.size.height;
    }
}

/// The first row of `block`, which diagnostics name; `fallback` without rows.
fn block_row(structure: &TableBox, block: &RowBlock, fallback: BoxId) -> BoxId {
    structure
        .rows
        .get(block.rows.start)
        .map_or(fallback, |row| row.id)
}

/// Adds the values of `block`'s cells in summed columns to `sums`; hidden
/// rows and cells show none.
fn add_sums(tree: &BoxTree, structure: &TableBox, block: &RowBlock, sums: &mut [i128]) {
    let Some(totals) = &structure.totals else {
        return;
    };
    let check_rows = structure.has_hidden_rows;
    let check_cells = structure.has_hidden_cells;
    for row in structure.rows.get(block.rows.clone()).unwrap_or(&[]) {
        if check_rows && tree.node(row.id).is_hidden() {
            continue;
        }
        for cell in structure.row_cells(row) {
            if (!check_cells || !tree.node(cell.id).is_hidden())
                && let (Some(value), Some(true)) = (cell.value, totals.sum.get(cell.place.col))
                && let Some(sum) = sums.get_mut(cell.place.col)
            {
                *sum += i128::from(value);
            }
        }
    }
}
