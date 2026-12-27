//! Tables: what the box tree keeps per table, the table algorithm that
//! sizes columns and rows (`sizing`), and how a sized table fragments
//! (`flow`). `borders` finds the lines of a table with collapsed borders.
//!
//! A table box's children are its rows in visual order (header, body,
//! footer); a row's children are its cells. Cells are block boxes laid out
//! at the size the table algorithm gives them; rows and cells are
//! atomic in pagination. The carried-forward and brought-forward rows of
//! running totals are generated boxes outside the children: they take part
//! in column sizing and are placed only where the table breaks.

mod borders;
mod flow;
mod sizing;
mod totals;

use std::ops::Range;

pub(crate) use borders::PlacedRow;
pub(super) use borders::{CollapsedBorders, GridRows, Line, Neighbor};
pub(crate) use flow::{RowBlock, TableFlow};
pub(super) use sizing::compute_table_layout;
pub(super) use totals::shape_totals;

use super::tree::BoxId;
use crate::ir::NumberFormat;
use crate::style::ColumnWidth;
use crate::table::{CellPlace, Section, TotalsContent};

/// The structure of one table box.
pub(crate) struct TableBox {
    /// The specified width of each column of the grid.
    pub(super) columns: Box<[ColumnWidth]>,
    /// Rows in visual order: header, body, footer.
    pub(super) rows: Box<[TableRow]>,
    /// Cells grouped by row in visual order; [`TableRow::cells`] indexes it.
    pub(super) cells: Box<[TableCell]>,
    pub(super) repeat_header: bool,
    pub(super) repeat_footer: bool,
    pub(super) totals: Option<Box<Totals>>,
    /// Whether a single body row may split across pages (`splitRows`).
    pub(super) split_rows: bool,
    /// Whether any row or cell in the table has `display: none`.
    pub(super) has_hidden_rows: bool,
    pub(super) has_hidden_cells: bool,
    /// Whether any cell spans more than one row.
    pub(super) has_row_span: bool,
    /// Space between rows, set by the table algorithm.
    pub(super) row_gap: f32,
    /// `None` for separate borders, which each box draws itself.
    pub(super) borders: Option<Box<CollapsedBorders>>,
}

impl TableBox {
    pub(super) fn row_cells(&self, row: &TableRow) -> &[TableCell] {
        self.cells.get(row.cells.clone()).unwrap_or(&[])
    }
}

pub(crate) struct TableRow {
    pub(super) id: BoxId,
    pub(super) section: Section,
    pub(super) cells: Range<usize>,
}

pub(crate) struct TableCell {
    pub(super) id: BoxId,
    pub(super) place: CellPlace,
    /// Integer minor units, summed in `sum` columns.
    pub(super) value: Option<i64>,
    /// Where the content sits in free space below it: 0 top, 0.5 middle, 1 bottom.
    pub(super) align: f32,
}

/// The generated running-total rows.
pub(crate) struct Totals {
    /// Per column: whether running totals sum it.
    pub(super) sum: Box<[bool]>,
    /// Per column: how its sums are written.
    pub(super) formats: Box<[Option<NumberFormat>]>,
    pub(super) carried: GeneratedRow,
    pub(super) brought: GeneratedRow,
}

impl Totals {
    /// The generated row with box `id`.
    pub(super) fn row(&self, id: BoxId) -> Option<&GeneratedRow> {
        [&self.carried, &self.brought]
            .into_iter()
            .find(|row| row.id == id)
    }
}

pub(crate) struct GeneratedRow {
    pub(super) id: BoxId,
    pub(super) cells: Box<[GeneratedCell]>,
}

pub(crate) struct GeneratedCell {
    pub(super) id: BoxId,
    /// The text box inside the cell.
    pub(super) text: BoxId,
    pub(super) col: usize,
    pub(super) col_span: usize,
    pub(super) content: TotalsContent,
    pub(super) align: f32,
}

/// The share of the free space above a cell's content for its
/// `vertical-align` (its own, else its row's): HTML aligns cells in the
/// middle; `baseline` and the text keywords align at the top for now.
pub(super) fn align_factor(align: Option<crate::style::VerticalAlign>) -> f32 {
    use crate::style::VerticalAlign;
    match align {
        None | Some(VerticalAlign::Middle) => 0.5,
        Some(VerticalAlign::Bottom) => 1.0,
        Some(
            VerticalAlign::Top
            | VerticalAlign::Baseline
            | VerticalAlign::TextTop
            | VerticalAlign::TextBottom
            | VerticalAlign::Sub
            | VerticalAlign::Super,
        ) => 0.0,
    }
}
