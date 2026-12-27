//! How a sized table fragments: the header rows and the footer rows each
//! form one block; body rows form blocks of rows that row spans join. A
//! table breaks only between body blocks.

use std::ops::Range;

use crate::layout::tree::{BoxId, BoxTree, Break};
use crate::table::Section;

/// Rows that stay together: their cells are painted whole.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowBlock {
    /// Visual row indices into the table's rows.
    pub(crate) rows: Range<usize>,
    /// Top and bottom relative to the table's border box.
    pub(crate) top: f32,
    pub(crate) bottom: f32,
    /// Break rules before the first and after the last row.
    pub(crate) break_before: Break,
    pub(crate) break_after: Break,
}

impl RowBlock {
    pub(crate) fn height(&self) -> f32 {
        self.bottom - self.top
    }
}

/// What pagination needs to fragment a table.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TableFlow {
    pub(crate) header: Option<RowBlock>,
    pub(crate) body: Box<[RowBlock]>,
    pub(crate) footer: Option<RowBlock>,
    pub(crate) repeat_header: bool,
    pub(crate) repeat_footer: bool,
    /// Space between rows (and between a block and a generated row).
    pub(crate) gap: f32,
    /// Space above and below the rows of a page where the table does not
    /// start or end, for half of a collapsed border.
    pub(crate) seams: [f32; 2],
    /// Heights of the carried-forward and brought-forward rows.
    pub(crate) totals: Option<(f32, f32)>,
}

impl BoxTree {
    /// The flow of the table box `id`; `None` for other boxes.
    pub(in crate::layout) fn table_flow(&self, id: BoxId) -> Option<TableFlow> {
        let table = self.node(id).table()?;
        let extent = |row: usize| {
            table.rows.get(row).map_or((0.0, 0.0), |row| {
                let layout = &self.node(row.id).layout;
                (layout.location.y, layout.location.y + layout.size.height)
            })
        };
        // Hidden rows are never placed: their cells join no rows, and a
        // block spans and breaks like its visible rows; without any, it is
        // left out.
        let check_hidden = table.has_hidden_rows;
        let hidden = |row: usize| {
            check_hidden
                && table
                    .rows
                    .get(row)
                    .is_none_or(|row| self.node(row.id).is_hidden())
        };
        let block = |rows: Range<usize>| -> Option<RowBlock> {
            let (first, last) = if check_hidden {
                let first = rows.clone().find(|&row| !hidden(row))?;
                let last = rows.clone().rfind(|&row| !hidden(row))?;
                (first, last)
            } else {
                if rows.is_empty() {
                    return None;
                }
                (rows.start, rows.end - 1)
            };
            Some(RowBlock {
                top: extent(first).0,
                bottom: extent(last).1,
                break_before: self.node(table.rows.get(first)?.id).breaks.before,
                break_after: self.node(table.rows.get(last)?.id).breaks.after,
                rows,
            })
        };
        let section = |wanted: Section| {
            let start = table.rows.iter().position(|row| row.section == wanted);
            start.map(|start| {
                let end = table.rows[start..]
                    .iter()
                    .position(|row| row.section != wanted)
                    .map_or(table.rows.len(), |offset| start + offset);
                start..end
            })
        };
        let mut body = Vec::new();
        if let Some(rows) = section(Section::Body) {
            body.reserve(rows.len());
            if !table.has_row_span {
                for index in rows {
                    if !hidden(index) {
                        let node = self.node(table.rows[index].id);
                        let layout = &node.layout;
                        body.push(RowBlock {
                            rows: index..index + 1,
                            top: layout.location.y,
                            bottom: layout.location.y + layout.size.height,
                            break_before: node.breaks.before,
                            break_after: node.breaks.after,
                        });
                    }
                }
            } else {
                // A block ends where no cell of it spans into the next row.
                let mut start = rows.start;
                let mut reach = rows.start;
                for index in rows.clone() {
                    if !hidden(index)
                        && let Some(row) = table.rows.get(index)
                    {
                        for cell in table.row_cells(row) {
                            reach = reach.max(cell.place.row + cell.place.row_span);
                        }
                    }
                    reach = reach.max(index + 1);
                    if reach <= index + 1 {
                        body.extend(block(start..index + 1));
                        start = index + 1;
                    }
                }
                if start < rows.end {
                    body.extend(block(start..rows.end));
                }
            }
        }
        let totals = table.totals.as_ref().map(|totals| {
            let height = |id: BoxId| self.node(id).layout.size.height;
            (height(totals.carried.id), height(totals.brought.id))
        });
        Some(TableFlow {
            header: section(Section::Header).and_then(block),
            body: body.into_boxed_slice(),
            footer: section(Section::Footer).and_then(block),
            repeat_header: table.repeat_header,
            repeat_footer: table.repeat_footer,
            gap: table.row_gap,
            seams: table
                .borders
                .as_ref()
                .map_or([0.0; 2], |borders| borders.seams),
            totals,
        })
    }
}
