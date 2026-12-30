//! Table validation: class strings, column formats, spans, values and the
//! fields of data-driven tables, checked before layout.

use std::fmt::Display;

use super::{
    Bounds, check_background, check_class_name, check_classes, check_markers, check_notes,
    check_style, count_node, count_nodes,
};
use crate::error::{Error, ErrorCode, invalid};
use crate::ir::{ChannelRange, RowChild, TableChild, TableNode};
use crate::table::{
    MAX_COL_SPAN, MAX_MINOR_UNITS, MAX_ROW_SPAN, MAX_VALUE, Section, row_cells, table_columns,
};

/// The most columns a table has, as wide as the widest column span.
const MAX_TABLE_COLUMNS: usize = MAX_COL_SPAN as usize;

/// Validates a table: class strings, column formats, running totals that
/// have a column to sum, rows that are header or footer but not both,
/// spans and values in range, and the column count.
pub(super) fn check_table(
    table: &TableNode,
    path: &dyn Display,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    let limits = bounds.limits;
    check_class_name(table.class_name.as_deref(), path, limits)?;
    check_style(table.style.as_deref(), path, limits)?;
    check_markers(&table.markers, false, path, bounds, nodes)?;
    check_classes(
        table.cell_class_name.as_deref(),
        || format!("{path}.cellClassName"),
        limits,
    )?;
    if table.columns.len() > MAX_TABLE_COLUMNS {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "table has {} columns, the limit is {MAX_TABLE_COLUMNS}",
                table.columns.len()
            ),
        )
        .at(format!("{path}.columns")));
    }
    for (index, column) in table.columns.iter().enumerate() {
        if let Some(crate::ir::StyleLength::Css(width)) = &column.width
            && width.len() > limits.max_class_name_bytes
        {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                "column width exceeds the CSS value byte limit",
            )
            .at(format!("{path}.columns[{index}].width")));
        }
        if let Some(format) = &column.format {
            let max = limits.max_text_bytes.min(256);
            for (name, value) in [
                ("decimal", &format.decimal),
                ("group", &format.group),
                ("prefix", &format.prefix),
                ("suffix", &format.suffix),
            ] {
                if value.as_ref().is_some_and(|value| value.len() > max) {
                    return Err(Error::new(
                        ErrorCode::LimitExceeded,
                        format!("number format {name} exceeds {max} bytes"),
                    )
                    .at(format!("{path}.columns[{index}].format.{name}")));
                }
            }
        }
        if let Some(minor_units) = column.format.as_ref().and_then(|format| format.minor_units)
            && minor_units > MAX_MINOR_UNITS
        {
            return Err(invalid(
                format!("minorUnits is {minor_units}, at most {MAX_MINOR_UNITS} are supported"),
                format!("{path}.columns[{index}].format.minorUnits"),
            ));
        }
    }
    check_data_fields(table, path, depth, nodes, bounds)?;
    let has_sum = table.columns.iter().any(|column| column.sum == Some(true));
    if let Some(totals) = &table.running_totals {
        let totals_path = &format_args!("{path}.runningTotals");
        check_class_name(totals.class_name.as_deref(), totals_path, limits)?;
        if !has_sum {
            return Err(invalid(
                "running totals need a column with `sum: true`",
                totals_path.to_string(),
            ));
        }
    }
    if let Some(totals) = &table.totals {
        let totals_path = &format_args!("{path}.totals");
        check_class_name(totals.class_name.as_deref(), totals_path, limits)?;
        if !has_sum {
            return Err(invalid(
                "a totals row needs a column with `sum: true`",
                totals_path.to_string(),
            ));
        }
    }
    let mut has_row_spans = false;
    for (row_index, TableChild::Row(row)) in table.children.iter().enumerate() {
        let row_path = &format_args!("{path}.children[{row_index}]");
        count_node(row_path, depth + 1, nodes, limits)?;
        check_class_name(row.class_name.as_deref(), row_path, limits)?;
        check_style(row.style.as_deref(), row_path, limits)?;
        check_background(row.background, row_path, bounds)?;
        if row.header == Some(true) && row.footer == Some(true) {
            return Err(invalid(
                "a row is a header or a footer row, not both",
                row_path.to_string(),
            ));
        }
        let mut row_columns = 0_usize;
        for (cell_index, cell) in row_cells(row).enumerate() {
            let cell_path = &format_args!("{row_path}.children[{cell_index}]");
            count_node(cell_path, depth + 2, nodes, limits)?;
            check_class_name(cell.class_name.as_deref(), cell_path, limits)?;
            check_style(cell.style.as_deref(), cell_path, limits)?;
            check_background(cell.background, cell_path, bounds)?;
            check_notes(&cell.notes, cell_path, bounds, nodes)?;
            if let Some(span) = cell.col_span
                && !(1..=MAX_COL_SPAN).contains(&span)
            {
                return Err(invalid(
                    format!("colSpan is {span}, it must be 1 to {MAX_COL_SPAN}"),
                    format!("{cell_path}.colSpan"),
                ));
            }
            if let Some(span) = cell.row_span {
                if !(1..=MAX_ROW_SPAN).contains(&span) {
                    return Err(invalid(
                        format!("rowSpan is {span}, it must be 1 to {MAX_ROW_SPAN}"),
                        format!("{cell_path}.rowSpan"),
                    ));
                }
                has_row_spans |= span > 1;
            }
            if let Some(value) = cell.value
                && !(-MAX_VALUE..=MAX_VALUE).contains(&value)
            {
                return Err(invalid(
                    format!(
                        "value {value} is not a safe integer; use minor units within ±{MAX_VALUE}"
                    ),
                    format!("{cell_path}.value"),
                ));
            }
            row_columns += usize::from(cell.col_span.unwrap_or(1));
            if row_columns > MAX_TABLE_COLUMNS {
                return Err(Error::new(
                    ErrorCode::LimitExceeded,
                    format!("the row spans more than {MAX_TABLE_COLUMNS} columns"),
                )
                .at(row_path.to_string()));
            }
            count_nodes(&cell.children, cell_path, depth + 3, nodes, bounds)?;
        }
    }
    if !has_row_spans {
        return Ok(());
    }
    let columns = table_columns(table);
    if columns > MAX_TABLE_COLUMNS {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("table has {columns} columns, the limit is {MAX_TABLE_COLUMNS}"),
        )
        .at(path.to_string()));
    }
    Ok(())
}

/// Validates what is particular to data-driven tables: cells in the
/// channel within its buffers, one data kind per column, element rows
/// without row spans placed within the data rows, one custom cell per row,
/// the rows and cells against the node limit. Element tables must not use
/// the data fields.
fn check_data_fields(
    table: &TableNode,
    path: &dyn Display,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    let limits = bounds.limits;
    let Some(rows) = table.rows else {
        return check_element_fields(table, path);
    };
    let rows_count = usize::try_from(rows).unwrap_or(usize::MAX);
    check_element_rows(table, rows, path)?;
    check_classes(
        table.row_class_name.as_deref(),
        || format!("{path}.rowClassName"),
        limits,
    )?;
    check_classes(
        table.header_class_name.as_deref(),
        || format!("{path}.headerClassName"),
        limits,
    )?;
    for (index, column) in table.columns.iter().enumerate() {
        let column_path = &format_args!("{path}.columns[{index}]");
        check_class_name(column.class_name.as_deref(), column_path, limits)?;
        match (column.text, column.values) {
            (Some(_), Some(_)) => {
                return Err(invalid(
                    "a column holds `text` or `values` cells, not both",
                    column_path.to_string(),
                ));
            }
            (Some(range), None) => {
                if let Some(field) = number_field(column) {
                    return Err(invalid(
                        format!("`{field}` needs number cells (`values`), this column has text"),
                        format!("{column_path}.{field}"),
                    ));
                }
                let cells = Cells {
                    rows: rows_count,
                    available: bounds.channel.text,
                    buffer: "ends",
                };
                cells.check(range, &format_args!("{column_path}.text"))?;
            }
            (None, Some(range)) => {
                let cells = Cells {
                    rows: rows_count,
                    available: bounds.channel.values,
                    buffer: "values",
                };
                cells.check(range, &format_args!("{column_path}.values"))?;
            }
            (None, None) => {
                if column.sum == Some(true) {
                    return Err(invalid(
                        "`sum` needs number cells (`values`)",
                        format!("{column_path}.sum"),
                    ));
                }
            }
        }
        check_custom_cells(column, rows_count, column_path, depth, nodes, bounds)?;
    }
    // The header row, the body rows and the totals row with their cells
    // count like element rows, before anything is allocated for them.
    let cells_per_row = table.columns.len().saturating_add(1);
    let generated = usize::from(table.columns.iter().any(|column| column.header.is_some()))
        + usize::from(table.totals.is_some());
    let added = rows_count
        .saturating_add(generated)
        .saturating_mul(cells_per_row);
    *nodes = nodes.saturating_add(added);
    if *nodes > limits.max_nodes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "document has more than {} nodes; the data table adds {added}",
                limits.max_nodes
            ),
        )
        .at(format!("{path}.rows")));
    }
    if depth + 2 > limits.max_depth {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("nodes are nested deeper than {} levels", limits.max_depth),
        )
        .at(path.to_string()));
    }
    Ok(())
}

/// Element rows of a data table: `before` places body rows within the
/// data rows, and row spans would cross data rows.
fn check_element_rows(table: &TableNode, rows: u32, path: &dyn Display) -> Result<(), Error> {
    for (index, TableChild::Row(row)) in table.children.iter().enumerate() {
        let row_path = format_args!("{path}.children[{index}]");
        if let Some(before) = row.before {
            if Section::of(row) != Section::Body {
                return Err(invalid(
                    "`before` places body rows; header and footer rows keep their sections",
                    format!("{row_path}.before"),
                ));
            }
            if before > rows {
                return Err(invalid(
                    format!("before is {before}, the table has {rows} data rows"),
                    format!("{row_path}.before"),
                ));
            }
        }
        for (cell_index, cell) in row_cells(row).enumerate() {
            if cell.row_span.is_some_and(|span| span > 1) {
                return Err(invalid(
                    "cells of the element rows of a data table span one row",
                    format!("{row_path}.children[{cell_index}].rowSpan"),
                ));
            }
        }
    }
    Ok(())
}

/// A column's custom cells: one per data row, placed and filled by the
/// column; their content counts like element content.
fn check_custom_cells(
    column: &crate::ir::TableColumn,
    rows: usize,
    column_path: &dyn Display,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    if column.cells.is_empty() {
        return Ok(());
    }
    let limits = bounds.limits;
    if column.cells.len() != rows {
        return Err(invalid(
            format!(
                "the column has {} cells, the table has {rows} rows",
                column.cells.len()
            ),
            format!("{column_path}.cells"),
        ));
    }
    for (row, RowChild::Cell(cell)) in column.cells.iter().enumerate() {
        let cell_path = &format_args!("{column_path}.cells[{row}]");
        check_class_name(cell.class_name.as_deref(), cell_path, limits)?;
        check_style(cell.style.as_deref(), cell_path, limits)?;
        check_background(cell.background, cell_path, bounds)?;
        check_notes(&cell.notes, cell_path, bounds, nodes)?;
        let field = [
            ("colSpan", cell.col_span.is_some()),
            ("rowSpan", cell.row_span.is_some()),
            ("value", cell.value.is_some()),
        ]
        .into_iter()
        .find_map(|(field, set)| set.then_some(field));
        if let Some(field) = field {
            return Err(invalid(
                format!(
                    "the cells of a data table column take no `{field}`; the column places them and holds their values"
                ),
                format!("{cell_path}.{field}"),
            ));
        }
        count_nodes(&cell.children, cell_path, depth + 3, nodes, bounds)?;
    }
    Ok(())
}

/// The first field of a column that only number cells can have.
fn number_field(column: &crate::ir::TableColumn) -> Option<&'static str> {
    if column.sum == Some(true) {
        Some("sum")
    } else if column.format.is_some() {
        Some("format")
    } else {
        None
    }
}

/// Element tables must not use the fields of data-driven tables.
fn check_element_fields(table: &TableNode, path: &dyn Display) -> Result<(), Error> {
    let field = [
        ("rowClassName", table.row_class_name.is_some()),
        ("headerClassName", table.header_class_name.is_some()),
        ("totals", table.totals.is_some()),
    ]
    .into_iter()
    .find_map(|(field, set)| set.then_some(field));
    if let Some(field) = field {
        return Err(invalid(
            format!("`{field}` belongs to data-driven tables, which have `rows`"),
            format!("{path}.{field}"),
        ));
    }
    for (index, TableChild::Row(row)) in table.children.iter().enumerate() {
        if row.before.is_some() {
            return Err(invalid(
                "`before` places rows among the data rows of data-driven tables, which have `rows`",
                format!("{path}.children[{index}].before"),
            ));
        }
    }
    for (index, column) in table.columns.iter().enumerate() {
        let field = [
            ("header", column.header.is_some()),
            ("className", column.class_name.is_some()),
            ("text", column.text.is_some()),
            ("values", column.values.is_some()),
            ("cells", !column.cells.is_empty()),
        ]
        .into_iter()
        .find_map(|(field, set)| set.then_some(field));
        if let Some(field) = field {
            return Err(invalid(
                format!("`{field}` belongs to columns of data-driven tables, which have `rows`"),
                format!("{path}.columns[{index}].{field}"),
            ));
        }
    }
    Ok(())
}

/// What a column's cell range is checked against.
struct Cells {
    rows: usize,
    /// Entries in the channel buffer; `None` if the document has none.
    available: Option<usize>,
    buffer: &'static str,
}

impl Cells {
    /// One cell per row, within the channel buffer.
    fn check(&self, range: ChannelRange, field_path: &dyn Display) -> Result<(), Error> {
        let len = usize::try_from(range.len).unwrap_or(usize::MAX);
        if len != self.rows {
            return Err(invalid(
                format!(
                    "the column has {len} cells, the table has {} rows",
                    self.rows
                ),
                field_path.to_string(),
            ));
        }
        let Some(available) = self.available else {
            return Err(invalid(
                format!("the document's channel has no `{}` buffer", self.buffer),
                field_path.to_string(),
            ));
        };
        let end = usize::try_from(range.at)
            .unwrap_or(usize::MAX)
            .saturating_add(len);
        if end > available {
            return Err(invalid(
                format!(
                    "cells {} to {end} are outside the channel's `{}`, which has {available}",
                    range.at, self.buffer
                ),
                field_path.to_string(),
            ));
        }
        Ok(())
    }
}
