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
//! reserve moves to the next page (`DoesNotFit`). A break between blocks
//! moves back over `break-after-avoid` / `break-before-avoid` rows
//! (`KeepWithNext`), and `break-before-page` / `break-after-page` rows
//! force one.

use super::{Checkpoint, Cont, Fragment, FragmentKind, Paginator, Step, WrapReason};
use crate::layout::table::{RowBlock, TableBox, TableFlow};
use crate::layout::tree::{BoxId, Break};

/// A body block placed on the current page, to move back to.
struct Placed {
    index: usize,
    /// State before the block and the gap above it.
    checkpoint: Checkpoint,
    /// The running sums before the block.
    sums: Box<[i128]>,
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
        let (start, mut sums, fresh) = match cont {
            Some(Cont::Table { next, sums }) => (next, sums, false),
            _ => (
                0,
                if structure.totals.is_some() {
                    vec![0; structure.columns.len()].into_boxed_slice()
                } else {
                    Box::default()
                },
                true,
            ),
        };
        let gap = table.gap;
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
            + repeated_footer.map_or(0.0, |footer| gap + footer.height());
        let after_end = table
            .footer
            .as_ref()
            .map_or(0.0, |footer| gap + footer.height())
            + flow.tail
            + tail;
        let head = if fresh { flow.head } else { 0.0 };
        let leading = [header.map(RowBlock::height), brought]
            .into_iter()
            .flatten()
            .map(|height| height + gap)
            .sum::<f32>();
        let page_empty = self.placed == 0;

        // Tables without body rows are atomic (`flow`).
        let Some(first) = table.body.get(start) else {
            return self.place_atomic(id, x, tail);
        };
        let after_first = if start + 1 < table.body.len() {
            after_continue
        } else {
            after_end
        };
        if !page_empty && !self.fits(head + leading + first.height() + after_first) {
            self.note(block_row(structure, first, id), WrapReason::DoesNotFit);
            return Step::Wrap;
        }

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
        let split = loop {
            let Some(block) = table.body.get(index) else {
                break None;
            };
            let gap_before = if placed.is_empty() { 0.0 } else { gap };
            if !placed.is_empty()
                && let Some(previous) = index.checked_sub(1).and_then(|i| table.body.get(i))
                && previous.break_after.max(block.break_before) == Break::Page
            {
                self.forced_break = true;
                break Some(index);
            }
            let after = if index + 1 < table.body.len() {
                after_continue
            } else {
                after_end
            };
            let fits = self.fits(gap_before + block.height() + after);
            if !fits {
                let row = block_row(structure, block, id);
                if let Some(target) = self.break_before(structure, table, &placed, index, row) {
                    if !sums.is_empty()
                        && let Some(restored) = placed.into_iter().find(|done| done.index == target)
                    {
                        sums = restored.sums;
                    }
                    break Some(target);
                }
                // The first block of the page is placed anyway.
                self.note(row, WrapReason::ForcedOversize);
            }
            placed.push(Placed {
                index,
                checkpoint: self.checkpoint(),
                sums: if sums.is_empty() {
                    Box::default()
                } else {
                    sums.clone()
                },
            });
            self.y += gap_before;
            self.place_rows(structure, block, x, !fits);
            if !sums.is_empty() {
                add_sums(structure, block, &mut sums);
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
                Step::Done
            }
            Some(next) => {
                if let Some(totals) = &structure.totals {
                    self.y += gap;
                    self.place_totals(totals.carried.id, x, &sums);
                }
                if let Some(footer) = repeated_footer {
                    self.y += gap;
                    self.place_rows(structure, footer, x, false);
                }
                self.close_box(box_index, false);
                Step::Split(Cont::Table { next, sums })
            }
        };
        // Absolutely positioned boxes whose containing block is the table
        // go with its first fragment, like those of other boxes.
        if fresh {
            self.place_hoisted(id, x, top);
        }
        step
    }

    /// Where the page breaks when body block `index` does not fit: before
    /// it, or before earlier blocks of this page that `avoid` breaks join
    /// to it, undoing their placement; `None` if no block was placed on
    /// this page yet.
    fn break_before(
        &mut self,
        structure: &TableBox,
        table: &TableFlow,
        placed: &[Placed],
        index: usize,
        row: BoxId,
    ) -> Option<usize> {
        let first = placed.first()?.index;
        self.note(row, WrapReason::DoesNotFit);
        let mut target = index;
        // The first block of the page stays, so the page makes progress.
        while target > first + 1 {
            let (Some(previous), Some(block)) =
                (table.body.get(target - 1), table.body.get(target))
            else {
                break;
            };
            if previous.break_after.max(block.break_before) != Break::Avoid {
                break;
            }
            target -= 1;
            self.note(
                block_row(structure, previous, row),
                WrapReason::KeepWithNext,
            );
        }
        if let Some(done) = placed.iter().find(|done| done.index == target) {
            self.retreat(done.checkpoint);
        }
        Some(target)
    }

    /// Places the rows of `block` at the current position: the rows'
    /// backgrounds and borders first, then their cells, so a cell spanning
    /// rows paints over the rows below its first.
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
        for row in rows {
            let row_node = self.tree.node(row.id);
            if row_node.is_hidden() {
                continue;
            }
            let layout = &row_node.layout;
            self.fragments.push(Fragment {
                node: row.id,
                x: x + layout.location.x,
                y: top + layout.location.y,
                height: layout.size.height,
                kind: FragmentKind::Box {
                    first: true,
                    last: true,
                },
            });
        }
        for row in rows {
            let row_node = self.tree.node(row.id);
            if row_node.is_hidden() {
                continue;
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

/// Adds the values of `block`'s cells in summed columns to `sums`.
fn add_sums(structure: &TableBox, block: &RowBlock, sums: &mut [i128]) {
    let Some(totals) = &structure.totals else {
        return;
    };
    for row in structure.rows.get(block.rows.clone()).unwrap_or(&[]) {
        for cell in structure.row_cells(row) {
            if let (Some(value), Some(true)) = (cell.value, totals.sum.get(cell.place.col))
                && let Some(sum) = sums.get_mut(cell.place.col)
            {
                *sum += i128::from(value);
            }
        }
    }
}
