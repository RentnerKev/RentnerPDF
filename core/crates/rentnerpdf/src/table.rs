//! Table structure shared by styling and layout: the order of header, body
//! and footer rows, cell placement with row and column spans, the number
//! format of `value` cells and the generated running-total rows.
//!
//! Styling and layout both walk a table with these helpers, so the styles
//! they pair with boxes (in document pre-order) stay in step.

use crate::channel::Channel;
use crate::ir::{CellNode, NumberFormat, RowChild, RowNode, TableChild, TableNode};

/// The largest magnitude of a cell `value`: JavaScript's
/// `Number.MAX_SAFE_INTEGER`, so values survive the JSON boundary exactly.
pub(crate) const MAX_VALUE: i64 = (1 << 53) - 1;

/// The most columns one cell spans, as in HTML.
pub(crate) const MAX_COL_SPAN: u16 = 1000;

/// The most rows one cell spans, as in HTML.
pub(crate) const MAX_ROW_SPAN: u16 = 65_534;

/// Columns beyond this are counted but not tracked while placing cells.
const GRID_GUARD: usize = 2 * MAX_COL_SPAN as usize;

/// The most digits after the decimal separator.
pub(crate) const MAX_MINOR_UNITS: u8 = 18;

/// Header rows come first and footer rows last, like `thead` and `tfoot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Section {
    Header,
    Body,
    Footer,
}

impl Section {
    pub(crate) fn of(row: &RowNode) -> Self {
        if row.header == Some(true) {
            Self::Header
        } else if row.footer == Some(true) {
            Self::Footer
        } else {
            Self::Body
        }
    }
}

/// Where a row sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RowPlace {
    /// Index among the table's children in the IR.
    pub(crate) child: usize,
    pub(crate) section: Section,
    /// Position and count within the section, for `first:`, `odd:`, ….
    pub(crate) index_in_section: usize,
    pub(crate) section_len: usize,
}

/// Where a cell sits in the column grid; rows are numbered in visual order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CellPlace {
    pub(crate) row: usize,
    pub(crate) col: usize,
    pub(crate) row_span: usize,
    pub(crate) col_span: usize,
}

/// Rows in visual order and the grid position of every cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TableGrid {
    /// Rows in visual order: header, body, footer, each in document order.
    pub(crate) rows: Vec<RowPlace>,
    /// Per IR row (by child index), the place of each of its cells.
    pub(crate) cells: Vec<Vec<CellPlace>>,
    pub(crate) columns: usize,
}

impl TableGrid {
    /// Places the cells like HTML's table model: each cell takes the next
    /// column not covered by a row span from above; row spans end at the
    /// end of their section.
    pub(crate) fn new(table: &TableNode) -> Self {
        let mut rows = Vec::with_capacity(table.children.len());
        let mut cells = vec![Vec::new(); table.children.len()];
        let columns = place_table(
            table,
            |row| rows.push(row),
            |child, cell| cells[child].push(cell),
        );
        Self {
            rows,
            cells,
            columns,
        }
    }
}

/// Counts columns with the same placement rules, without storing the grid.
pub(crate) fn table_columns(table: &TableNode) -> usize {
    place_table(table, |_| {}, |_, _| {})
}

fn place_table(
    table: &TableNode,
    mut place_row: impl FnMut(RowPlace),
    mut place_cell: impl FnMut(usize, CellPlace),
) -> usize {
    let mut order: Vec<(usize, Section)> = table
        .children
        .iter()
        .enumerate()
        .map(|(child, TableChild::Row(row))| (child, Section::of(row)))
        .collect();
    // A stable sort keeps document order within each section.
    order.sort_by_key(|&(_, section)| section);
    let mut columns = table.columns.len();
    let mut start = 0;
    while start < order.len() {
        let section = order[start].1;
        let end = order[start..]
            .iter()
            .position(|&(_, other)| other != section)
            .map_or(order.len(), |offset| start + offset);
        // Columns covered by row spans from earlier rows of the section:
        // the visual row index up to which each column stays covered.
        let mut covered: Vec<usize> = Vec::new();
        for (position, &(child, _)) in order[start..end].iter().enumerate() {
            let row = start + position;
            let TableChild::Row(row_node) = &table.children[child];
            let mut col = 0;
            for cell in row_cells(row_node) {
                while covered.get(col).is_some_and(|&until| until > row) {
                    col += 1;
                }
                let col_span = usize::from(cell.col_span.unwrap_or(1).max(1));
                let row_span = usize::from(cell.row_span.unwrap_or(1).max(1)).min(end - row);
                // Decoding rejects more than `MAX_COL_SPAN` columns; the
                // bound keeps memory small until it does.
                let end_col = (col + col_span).min(GRID_GUARD);
                if covered.len() < end_col {
                    covered.resize(end_col, 0);
                }
                for slot in covered
                    .get_mut(col.min(end_col)..end_col)
                    .unwrap_or(&mut [])
                {
                    *slot = row + row_span;
                }
                place_cell(
                    child,
                    CellPlace {
                        row,
                        col,
                        row_span,
                        col_span,
                    },
                );
                col += col_span;
            }
            columns = columns.max(col);
            place_row(RowPlace {
                child,
                section,
                index_in_section: position,
                section_len: end - start,
            });
        }
        columns = columns.max(covered.len());
        start = end;
    }
    columns
}

/// A row of a data table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DataRow {
    /// Element row `children[index]`.
    Element(usize),
    /// The header row built from the columns' `header`s.
    Header,
    /// Body row `index` of the channel.
    Data(usize),
    /// The `totals` row.
    Totals,
}

/// Where a row of a data table sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DataPlace {
    pub(crate) row: DataRow,
    pub(crate) section: Section,
    /// Position and count within the section, for `first:`, `odd:`, ….
    pub(crate) index_in_section: usize,
    pub(crate) section_len: usize,
}

/// The rows of a data table in visual order: element header rows, the
/// header row built from the columns, the data rows with each element body
/// row before data row `before` (after the last without it), the totals
/// row, element footer rows. Styling and layout both walk it.
pub(crate) struct DataRows {
    header: Vec<usize>,
    /// Element body rows by place, stable: `(before, child)`.
    body: Vec<(usize, usize)>,
    footer: Vec<usize>,
    columns_header: bool,
    rows: usize,
    totals: bool,
    /// The widest row: the columns, or an element row spanning more.
    columns: usize,
}

impl DataRows {
    pub(crate) fn new(table: &TableNode) -> Self {
        let rows = table
            .rows
            .and_then(|rows| usize::try_from(rows).ok())
            .unwrap_or(0);
        let mut plan = Self {
            header: Vec::new(),
            body: Vec::new(),
            footer: Vec::new(),
            columns_header: table.columns.iter().any(|column| column.header.is_some()),
            rows,
            totals: table.totals.is_some(),
            columns: table.columns.len(),
        };
        for (child, TableChild::Row(row)) in table.children.iter().enumerate() {
            match Section::of(row) {
                Section::Header => plan.header.push(child),
                Section::Footer => plan.footer.push(child),
                Section::Body => {
                    let before = row
                        .before
                        .and_then(|before| usize::try_from(before).ok())
                        .map_or(rows, |before| before.min(rows));
                    plan.body.push((before, child));
                }
            }
            let width = row_cells(row)
                .map(|cell| usize::from(cell.col_span.unwrap_or(1).max(1)))
                .fold(0_usize, usize::saturating_add);
            plan.columns = plan.columns.max(width.min(GRID_GUARD));
        }
        plan.body.sort_by_key(|&(before, _)| before);
        plan
    }

    /// The column count of the table's grid.
    pub(crate) fn columns(&self) -> usize {
        self.columns
    }

    /// Whether element rows are mixed in.
    pub(crate) fn has_elements(&self) -> bool {
        !(self.header.is_empty() && self.body.is_empty() && self.footer.is_empty())
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = DataPlace> + '_ {
        let header = self
            .header
            .iter()
            .map(|&child| DataRow::Element(child))
            .chain(self.columns_header.then_some(DataRow::Header));
        let body = (0..=self.rows).flat_map(move |row| {
            let start = self.body.partition_point(|&(before, _)| before < row);
            let end = self.body.partition_point(|&(before, _)| before <= row);
            self.body
                .get(start..end)
                .unwrap_or(&[])
                .iter()
                .map(|&(_, child)| DataRow::Element(child))
                .chain((row < self.rows).then_some(DataRow::Data(row)))
        });
        let footer = self
            .totals
            .then_some(DataRow::Totals)
            .into_iter()
            .chain(self.footer.iter().map(|&child| DataRow::Element(child)));
        let place = |section: Section, len: usize| {
            move |(index_in_section, row): (usize, DataRow)| DataPlace {
                row,
                section,
                index_in_section,
                section_len: len,
            }
        };
        let header_len = self.header.len() + usize::from(self.columns_header);
        let body_len = self.rows.saturating_add(self.body.len());
        let footer_len = self.footer.len() + usize::from(self.totals);
        header
            .enumerate()
            .map(place(Section::Header, header_len))
            .chain(body.enumerate().map(place(Section::Body, body_len)))
            .chain(footer.enumerate().map(place(Section::Footer, footer_len)))
    }
}

/// The places of the cells of an element row of a data table: next to
/// each other, one row high.
pub(crate) fn data_row_places(
    row: &RowNode,
    visual: usize,
) -> impl Iterator<Item = CellPlace> + '_ {
    let mut col = 0_usize;
    row_cells(row).map(move |cell| {
        let col_span = usize::from(cell.col_span.unwrap_or(1).max(1));
        let place = CellPlace {
            row: visual,
            col,
            row_span: 1,
            col_span,
        };
        col = col.saturating_add(col_span);
        place
    })
}

/// The cells of a row in document order.
pub(crate) fn row_cells(row: &RowNode) -> impl ExactSizeIterator<Item = &CellNode> {
    row.children.iter().map(|RowChild::Cell(cell)| cell)
}

/// The value a cell displays when it has no child nodes.
pub(crate) fn displayed_value(cell: &CellNode) -> Option<i64> {
    if cell.children.is_empty() {
        cell.value
    } else {
        None
    }
}

/// The text a cell without children shows for its `value`.
pub(crate) fn value_text(cell: &CellNode, format: Option<&NumberFormat>) -> Option<String> {
    displayed_value(cell).map(|value| format_value(i128::from(value), format))
}

/// Writes integer minor units with a [`NumberFormat`]: `-` for negative
/// values, then the prefix, the grouped integer part, the decimal
/// separator with `minorUnits` digits, and the suffix.
pub(crate) fn format_value(value: i128, format: Option<&NumberFormat>) -> String {
    let minor = usize::from(
        format
            .and_then(|format| format.minor_units)
            .unwrap_or(0)
            .min(MAX_MINOR_UNITS),
    );
    // An unsigned i128 magnitude takes at most 39 decimal digits.
    let mut digits = [b'0'; 39];
    let magnitude = value.unsigned_abs();
    let mut first = digits.len();
    if let Ok(mut magnitude) = u64::try_from(magnitude) {
        while magnitude != 0 {
            first -= 1;
            digits[first] += (magnitude % 10) as u8;
            magnitude /= 10;
        }
    } else {
        let mut magnitude = magnitude;
        while magnitude != 0 {
            first -= 1;
            digits[first] += (magnitude % 10) as u8;
            magnitude /= 10;
        }
    }
    let integer_end = digits.len() - minor;
    first = first.min(integer_end - 1);
    let integer = &digits[first..integer_end];
    let group = format
        .and_then(|format| format.group.as_deref())
        .unwrap_or("");
    let decimal = format
        .and_then(|format| format.decimal.as_deref())
        .unwrap_or(".");
    let prefix = format
        .and_then(|format| format.prefix.as_deref())
        .unwrap_or("");
    let suffix = format
        .and_then(|format| format.suffix.as_deref())
        .unwrap_or("");
    let groups = (integer.len() - 1) / 3;
    let mut out = String::with_capacity(
        usize::from(value < 0)
            + prefix.len()
            + integer.len()
            + groups * group.len()
            + usize::from(minor > 0) * decimal.len()
            + minor
            + suffix.len(),
    );
    if value < 0 {
        out.push('-');
    }
    out.push_str(prefix);
    for (index, &digit) in integer.iter().enumerate() {
        if index > 0 && (integer.len() - index) % 3 == 0 {
            out.push_str(group);
        }
        out.push(char::from(digit));
    }
    if minor > 0 {
        out.push_str(decimal);
        out.extend(digits[integer_end..].iter().copied().map(char::from));
    }
    out.push_str(suffix);
    out
}

/// What a generated running-total cell shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TotalsContent {
    /// The row's label; spans the columns before the first `sum` column.
    Label,
    /// The running sum of this column.
    Sum,
    Empty,
}

/// One cell of a generated running-total row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TotalsCell {
    pub(crate) col: usize,
    pub(crate) col_span: usize,
    pub(crate) content: TotalsContent,
}

/// Which running-total row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TotalsRow {
    /// At the bottom of a page the table continues from.
    CarriedForward,
    /// Below the header on the page the table continues on.
    BroughtForward,
}

impl TotalsRow {
    pub(crate) const BOTH: [Self; 2] = [Self::CarriedForward, Self::BroughtForward];
}

/// The cells of both running-total rows: the label over the columns before
/// the first `sum` column (none if a `sum` column comes first), then one
/// cell per column.
pub(crate) fn totals_cells(table: &TableNode, columns: usize) -> Vec<TotalsCell> {
    let is_sum = |col: usize| {
        table
            .columns
            .get(col)
            .is_some_and(|column| column.sum == Some(true))
    };
    let first_sum = (0..columns).find(|&col| is_sum(col)).unwrap_or(columns);
    let mut cells = Vec::with_capacity(columns.saturating_sub(first_sum) + 1);
    if first_sum > 0 {
        cells.push(TotalsCell {
            col: 0,
            col_span: first_sum,
            content: TotalsContent::Label,
        });
    }
    for col in first_sum..columns {
        cells.push(TotalsCell {
            col,
            col_span: 1,
            content: if is_sum(col) {
                TotalsContent::Sum
            } else {
                TotalsContent::Empty
            },
        });
    }
    cells
}

/// The widest text a running sum of each `sum` column can show, for sizing
/// the generated rows before pagination: the largest magnitude any running
/// sum reaches, with a sign if any running sum is negative. Indexed by
/// column; `None` for columns that are not summed.
pub(crate) fn widest_sums(table: &TableNode, grid: &TableGrid) -> Vec<Option<String>> {
    let mut sums = RunningSums::new(grid.columns);
    for row in &grid.rows {
        if row.section != Section::Body {
            continue;
        }
        let TableChild::Row(row_node) = &table.children[row.child];
        for (cell, place) in row_cells(row_node).zip(&grid.cells[row.child]) {
            let Some(value) = cell.value else {
                continue;
            };
            sums.add(place.col, value);
        }
    }
    sums.widest(table)
}

/// Running sums per column, with the largest magnitude each one reaches and
/// whether any of them turns negative.
struct RunningSums {
    running: Vec<i128>,
    largest: Vec<u128>,
    negative: Vec<bool>,
}

impl RunningSums {
    fn new(columns: usize) -> Self {
        Self {
            running: vec![0; columns],
            largest: vec![0; columns],
            negative: vec![false; columns],
        }
    }

    /// Adds `value` to the running sum of `col`; columns out of range are
    /// ignored.
    fn add(&mut self, col: usize, value: i64) {
        if let Some(sum) = self.running.get_mut(col) {
            *sum += i128::from(value);
            self.largest[col] = self.largest[col].max(sum.unsigned_abs());
            self.negative[col] |= *sum < 0;
        }
    }

    /// The widest text a running sum of each `sum` column shows; `None` for
    /// columns that are not summed.
    fn widest(&self, table: &TableNode) -> Vec<Option<String>> {
        (0..self.running.len())
            .map(|col| {
                let column = table.columns.get(col)?;
                if column.sum != Some(true) {
                    return None;
                }
                let magnitude = i128::try_from(self.largest[col]).unwrap_or(i128::MAX);
                let value = if self.negative[col] {
                    -magnitude
                } else {
                    magnitude
                };
                Some(format_value(value, column.format.as_ref()))
            })
            .collect()
    }
}

/// The sums of a data table's `sum` columns, indexed by column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DataSums {
    /// The sum over all body rows: the footer's totals.
    pub(crate) totals: Vec<i128>,
    /// The widest text a running sum shows, like [`widest_sums`]; `None`
    /// for columns that are not summed.
    pub(crate) widest: Vec<Option<String>>,
}

/// Sums the number cells of a data table's `sum` columns: the data rows'
/// and the `value`s of element body rows, in the order of `plan`.
pub(crate) fn data_sums(table: &TableNode, plan: &DataRows, channel: &Channel) -> DataSums {
    let count = table.columns.len();
    let summed: Vec<usize> = (0..count)
        .filter(|&col| table.columns[col].sum == Some(true))
        .collect();
    let mut sums = RunningSums::new(count);
    if plan.body.is_empty() {
        // Column by column: the common case reads each buffer in order.
        for &col in &summed {
            if let Some(range) = table.columns[col].values {
                for row in 0..plan.rows {
                    if let Some(value) = channel.value(range, row) {
                        sums.add(col, value);
                    }
                }
            }
        }
    } else {
        for place in plan.iter().filter(|place| place.section == Section::Body) {
            match place.row {
                DataRow::Data(row) => {
                    for &col in &summed {
                        if let Some(value) = table.columns[col]
                            .values
                            .and_then(|range| channel.value(range, row))
                        {
                            sums.add(col, value);
                        }
                    }
                }
                DataRow::Element(child) => {
                    let TableChild::Row(row) = &table.children[child];
                    for (cell, place) in row_cells(row).zip(data_row_places(row, 0)) {
                        if let Some(value) = cell.value
                            && summed.contains(&place.col)
                        {
                            sums.add(place.col, value);
                        }
                    }
                }
                DataRow::Header | DataRow::Totals => {}
            }
        }
    }
    let widest = sums.widest(table);
    DataSums {
        totals: sums.running,
        widest,
    }
}

#[cfg(test)]
mod tests;
