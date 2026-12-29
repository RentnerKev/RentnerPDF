//! Styling tables: rows count `first:`, `odd:`, … within their section,
//! cells get the table's `cellClassName` before their own classes and the
//! text alignment of their column, `value` cells and the generated
//! running-total rows get the styles of the text they show.
//!
//! Styles are pushed in the order the box tree consumes them: the table,
//! then each row in document order with its cells and their content, then
//! the carried-forward and the brought-forward row.
//!
//! Styling visits data-driven rows in visual order (`DataRows`): the
//! header row (if a column has a `header`), every body row and the totals
//! row, each with one cell and one text style per column (the totals row:
//! per generated cell), element rows like those of element tables, then
//! the running-total rows. Body rows that differ only in their index get
//! the same styles, so one template is stored per set of `first:`,
//! `last:`, `odd:` and `even:` conditions; a column's custom cells
//! (`cells`) are styled one by one, with their content.

use std::borrow::Cow;
use std::fmt::Display;

use super::inherited::Inherited;
use super::{BetweenUse, ComputedId, NodeStyle, Styler, UNSTYLED};
use crate::error::Error;
use crate::ir::{self, CellNode, RowNode, StyleLength, TableChild, TableNode};
use crate::style::decl::{TextAlign, Track, TrackBreadth};
use crate::style::units::Length;
use crate::style::utilities::parse_track_list;
use crate::style::variant::{Conditions, NodeContext};
use crate::table::{
    DataRow, DataRows, TableGrid, TotalsRow, data_row_places, displayed_value, row_cells,
    totals_cells,
};
use crate::warning::{Warning, WarningCode};

/// What layout needs from a table's own description.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TableStyle {
    /// One width per column of the table's grid.
    pub(crate) columns: Box<[ColumnWidth]>,
    /// The grid already built for an element table.
    pub(crate) grid: Option<TableGrid>,
    body_rows: Box<[SharedRow]>,
}

impl TableStyle {
    pub(crate) fn body_style_index(&self, context: &NodeContext) -> Option<usize> {
        let conditions = context.conditions();
        self.body_rows
            .iter()
            .position(|row| row.conditions == conditions)
    }

    pub(crate) fn body_style_variants(&self) -> impl Iterator<Item = &[NodeStyle]> {
        self.body_rows.iter().map(|row| row.styles.as_slice())
    }
}

/// The specified width of a table column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ColumnWidth {
    /// Between the content's min-content and max-content width; takes the
    /// free space when no column is `fr`.
    Auto,
    MinContent,
    MaxContent,
    /// A length; percentages refer to the table's content width. The
    /// column is never narrower than its min-content width.
    Length(Length),
    /// A share of the free space, at least the min-content width.
    Fr(f32),
}

struct RowStyle<'a> {
    class_name: Option<&'a str>,
    context: &'a NodeContext,
    has_image: bool,
    path: &'a dyn Display,
}

/// What the cells of a row take from it.
struct RowValues<'i> {
    style: ComputedId,
    inherited: Cow<'i, Inherited>,
    /// The row's style if it puts lines between its cells.
    between: Option<ComputedId>,
}

/// Where a cell sits and what it shows.
struct CellAt<'a> {
    path: &'a dyn Display,
    col: usize,
    /// Position and count among the row's cells.
    index: usize,
    count: usize,
    /// The column's classes, between the table's and the cell's own.
    column_classes: Option<&'a str>,
    /// One generated text instead of the cell's children.
    text: bool,
}

/// The styles of a data row for one set of conditions, and what its cells
/// inherit.
#[derive(Debug, Clone, PartialEq)]
struct SharedRow {
    conditions: Conditions,
    styles: Vec<NodeStyle>,
}

impl Styler<'_> {
    /// Styles the rows, cells and generated rows of `table`, which has the
    /// style `style` and passes `inherited` on; returns the column widths.
    ///
    /// `divide-*` on the table applies to every row but the last one of the
    /// whole table. The running-total rows always stand before it.
    pub(super) fn table(
        &mut self,
        table: &TableNode,
        path: &dyn Display,
        inherited: &Inherited,
        style: ComputedId,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<TableStyle, Error> {
        self.check_sums(table, path)?;
        let between = self.between(style);
        if table.rows.is_some() {
            return self.data_table(table, path, inherited, between, nodes);
        }
        let grid = TableGrid::new(table);
        let mut columns = Vec::with_capacity(grid.columns);
        for col in 0..grid.columns {
            columns.push(self.column_width(table, col, path)?);
        }
        let mut places = vec![None; table.children.len()];
        for row in &grid.rows {
            if let Some(place) = places.get_mut(row.child) {
                *place = Some(*row);
            }
        }
        let direction = inherited.layout_direction();
        let last = grid.rows.last().map(|place| place.child);
        for (index, TableChild::Row(row)) in table.children.iter().enumerate() {
            let row_path = &format_args!("{path}.children[{index}]");
            let context = places
                .get(index)
                .copied()
                .flatten()
                .map_or_else(NodeContext::default, |place| {
                    NodeContext::new(place.index_in_section, place.section_len, direction)
                })
                .with_direction(direction)
                .with_between(between, last == Some(index));
            let cols = grid.cells.get(index).map_or(&[][..], Vec::as_slice);
            self.element_row(
                table,
                row,
                row_path,
                &context,
                cols.iter().map(|place| place.col),
                inherited,
                nodes,
            )?;
        }
        self.running_totals(table, grid.columns, path, inherited, between, nodes)?;
        Ok(TableStyle {
            columns: columns.into_boxed_slice(),
            grid: Some(grid),
            body_rows: Box::default(),
        })
    }

    /// `NO_EFFECT` for a `sum` column of a table that shows no sums.
    fn check_sums(&mut self, table: &TableNode, path: &dyn Display) -> Result<(), Error> {
        if table.totals.is_some() || table.running_totals.is_some() {
            return Ok(());
        }
        let Some(index) = table
            .columns
            .iter()
            .position(|column| column.sum == Some(true))
        else {
            return Ok(());
        };
        self.report(
            Warning::new(
                WarningCode::NoEffect,
                "`sum` has no effect: set `runningTotals` on the table, or `totals` if the table has `data`",
            ),
            "sum",
            &format_args!("{path}.columns[{index}].sum"),
        )
    }

    /// Styles element row `row` and its cells, whose columns are `cols`.
    #[allow(clippy::too_many_arguments)]
    fn element_row(
        &mut self,
        table: &TableNode,
        row: &RowNode,
        row_path: &dyn Display,
        context: &NodeContext,
        mut cols: impl Iterator<Item = usize>,
        inherited: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let row_style = RowStyle {
            class_name: row.class_name.as_deref(),
            context,
            has_image: row.background.is_some(),
            path: row_path,
        };
        let values = self.row_start(&row_style, row.style.as_deref(), inherited, nodes)?;
        let count = row.children.len();
        for (index, cell) in row_cells(row).enumerate() {
            let col = cols.next().unwrap_or(0);
            let at = CellAt {
                path: &format_args!("{row_path}.children[{index}]"),
                col,
                index,
                count,
                column_classes: None,
                text: displayed_value(cell).is_some(),
            };
            self.cell(table, cell, &at, &values, nodes)?;
        }
        Ok(())
    }

    /// Styles a cell and its content: its children, or the one text it
    /// shows.
    fn cell(
        &mut self,
        table: &TableNode,
        cell: &CellNode,
        at: &CellAt<'_>,
        row: &RowValues<'_>,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let row_inherited = row.inherited.as_ref();
        let own = joined(at.column_classes, cell.class_name.as_deref());
        let class_name = joined(table.cell_class_name.as_deref(), own.as_deref());
        let cell_direction =
            row_inherited.resolve_dir(cell.dir, || super::auto_direction(&cell.children));
        let style = self.node(
            class_name.as_deref(),
            cell.style.as_deref(),
            &NodeContext::new(at.index, at.count, cell_direction.layout())
                .with_between(row.between, at.index + 1 == at.count),
            row_inherited,
            at.path,
        )?;
        // Classes of the table and the column are for all of their cells.
        if class_name == cell.class_name.as_deref().map(Cow::Borrowed) {
            self.check_background(style, cell.background.is_some(), at.path)?;
        }
        let cell_inherited = row_inherited.child_with(
            self.styles.pools.computed(style),
            Some(cell_direction),
            cell.lang.as_deref(),
            column_align(table, at.col),
        );
        nodes.push(self.styles.node(&cell_inherited, style, false)?);
        if at.text {
            nodes.push(self.styles.node(&cell_inherited, UNSTYLED, true)?);
        } else {
            self.inside(row.style, |styler| {
                styler.children(&cell.children, at.path, &cell_inherited, style, nodes)
            })?;
        }
        Ok(())
    }

    /// Styles the carried-forward and brought-forward rows of `table`.
    fn running_totals(
        &mut self,
        table: &TableNode,
        columns: usize,
        path: &dyn Display,
        inherited: &Inherited,
        between: Option<ComputedId>,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let Some(totals) = &table.running_totals else {
            return Ok(());
        };
        let totals_path = &format_args!("{path}.runningTotals");
        let context = NodeContext::default()
            .with_direction(inherited.layout_direction())
            .with_between(between, false);
        for _ in TotalsRow::BOTH {
            self.generated_row(
                table,
                columns,
                RowStyle {
                    class_name: totals.class_name.as_deref(),
                    context: &context,
                    has_image: false,
                    path: totals_path,
                },
                &format_args!("{path}.cellClassName"),
                inherited,
                nodes,
            )?;
        }
        Ok(())
    }

    /// Styles a generated row with the label and sum cells of
    /// `totals_cells`: the row, then a cell and a text style per cell.
    fn generated_row(
        &mut self,
        table: &TableNode,
        columns: usize,
        row: RowStyle<'_>,
        cell_path: &dyn Display,
        inherited: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let cells = totals_cells(table, columns);
        let values = self.row_start(&row, None, inherited, nodes)?;
        for (index, cell) in cells.iter().enumerate() {
            self.text_cell(
                table.cell_class_name.as_deref(),
                &NodeContext::new(index, cells.len(), inherited.layout_direction())
                    .with_between(values.between, index + 1 == cells.len()),
                cell_path,
                column_align(table, cell.col),
                &values,
                nodes,
            )?;
        }
        Ok(())
    }

    /// Styles a data-driven table with `rows` body rows; see the module
    /// documentation for the order.
    fn data_table(
        &mut self,
        table: &TableNode,
        path: &dyn Display,
        inherited: &Inherited,
        between: Option<ComputedId>,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<TableStyle, Error> {
        let plan = DataRows::new(table);
        let count = plan.columns();
        let mut columns = Vec::with_capacity(count);
        for col in 0..count {
            columns.push(self.column_width(table, col, path)?);
        }
        let direction = inherited.layout_direction();
        let custom_columns: Vec<_> = table
            .columns
            .iter()
            .enumerate()
            .filter(|(_, column)| !column.cells.is_empty())
            .collect();
        let row_path = &format_args!("{path}.rowClassName");
        let mut shared: Vec<(SharedRow, RowValues<'_>)> = Vec::new();
        for (index, place) in plan.iter().enumerate() {
            // Data rows with the same conditions agree about the last row:
            // only the last one of the body can be the last of the table.
            let context = NodeContext::new(place.index_in_section, place.section_len, direction)
                .with_between(between, index + 1 == plan.len());
            match place.row {
                DataRow::Element(child) => {
                    let Some(TableChild::Row(row)) = table.children.get(child) else {
                        continue;
                    };
                    self.element_row(
                        table,
                        row,
                        &format_args!("{path}.children[{child}]"),
                        &context,
                        data_row_places(row, 0).map(|place| place.col),
                        inherited,
                        nodes,
                    )?;
                }
                DataRow::Header => {
                    let row_path = &format_args!("{path}.headerClassName");
                    let (header, _) = self.data_row(
                        table,
                        RowStyle {
                            class_name: table.header_class_name.as_deref(),
                            context: &context,
                            has_image: false,
                            path: row_path,
                        },
                        path,
                        inherited,
                        false,
                    )?;
                    nodes.extend(header.styles);
                }
                DataRow::Data(row) => {
                    let conditions = context.conditions();
                    let index = match shared
                        .iter()
                        .position(|(other, _)| other.conditions == conditions)
                    {
                        Some(index) => index,
                        None => {
                            let row = self.data_row(
                                table,
                                RowStyle {
                                    class_name: table.row_class_name.as_deref(),
                                    context: &context,
                                    has_image: false,
                                    path: row_path,
                                },
                                path,
                                inherited,
                                true,
                            )?;
                            shared.push(row);
                            shared.len() - 1
                        }
                    };
                    let (template, values) = &shared[index];
                    self.generated_boxes += template.styles.len();
                    self.custom_row(table, row, &custom_columns, values, path, nodes)?;
                }
                DataRow::Totals => {
                    if let Some(totals) = &table.totals {
                        self.generated_row(
                            table,
                            count,
                            RowStyle {
                                class_name: totals.class_name.as_deref(),
                                context: &context,
                                has_image: false,
                                path: &format_args!("{path}.totals"),
                            },
                            &format_args!("{path}.cellClassName"),
                            inherited,
                            nodes,
                        )?;
                    }
                }
            }
        }
        self.running_totals(table, count, path, inherited, between, nodes)?;
        Ok(TableStyle {
            columns: columns.into_boxed_slice(),
            grid: None,
            body_rows: shared.into_iter().map(|(row, _)| row).collect(),
        })
    }

    /// Stores only the explicitly styled custom cells in the traversal.
    fn custom_row(
        &mut self,
        table: &TableNode,
        row: usize,
        columns: &[(usize, &ir::TableColumn)],
        values: &RowValues<'_>,
        path: &dyn Display,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        for &(col, column) in columns {
            if let Some(ir::RowChild::Cell(cell)) = column.cells.get(row) {
                let at = CellAt {
                    path: &format_args!("{path}.columns[{col}].cells[{row}]"),
                    col,
                    index: col,
                    count: table.columns.len(),
                    column_classes: column.class_name.as_deref(),
                    text: cell.children.is_empty(),
                };
                self.generated_boxes -= 2;
                self.cell(table, cell, &at, values, nodes)?;
            }
        }
        Ok(())
    }

    /// The styles of one row of a data table: the row, then a cell and a
    /// text style per column. Body cells take their column's classes after
    /// the table's `cellClassName`; header cells only the latter.
    fn data_row<'i>(
        &mut self,
        table: &TableNode,
        row: RowStyle<'_>,
        path: &dyn Display,
        inherited: &'i Inherited,
        body: bool,
    ) -> Result<(SharedRow, RowValues<'i>), Error> {
        let count = table.columns.len();
        let mut styles = Vec::with_capacity(2 * count + 1);
        let values = self.row_start(&row, None, inherited, &mut styles)?;
        for (col, column) in table.columns.iter().enumerate() {
            let own = if body {
                column.class_name.as_deref()
            } else {
                None
            };
            let class_name = joined(table.cell_class_name.as_deref(), own);
            self.text_cell(
                class_name.as_deref(),
                &NodeContext::new(col, count, inherited.layout_direction())
                    .with_between(values.between, col + 1 == count),
                &format_args!("{path}.columns[{col}]"),
                column_align(table, col),
                &values,
                &mut styles,
            )?;
        }
        Ok((
            SharedRow {
                conditions: row.context.conditions(),
                styles,
            },
            values,
        ))
    }

    /// Styles a row: pushes its style and returns what its cells take from it.
    fn row_start<'i>(
        &mut self,
        row: &RowStyle<'_>,
        style: Option<&ir::Style>,
        inherited: &'i Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<RowValues<'i>, Error> {
        let style = self.node(row.class_name, style, row.context, inherited, row.path)?;
        self.check_between(style, BetweenUse::TableParts, row.path)?;
        self.check_background(style, row.has_image, row.path)?;
        let row_inherited = inherited.child(self.styles.pools.computed(style));
        nodes.push(self.styles.node(&row_inherited, style, false)?);
        Ok(RowValues {
            style,
            inherited: row_inherited,
            between: self.between(style),
        })
    }

    /// Styles a generated cell with the column alignment `align` and the
    /// one text it shows.
    fn text_cell(
        &mut self,
        class_name: Option<&str>,
        context: &NodeContext,
        path: &dyn Display,
        align: Option<TextAlign>,
        row: &RowValues<'_>,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let row_inherited = row.inherited.as_ref();
        let style = self.node(class_name, None, context, row_inherited, path)?;
        let cell_inherited =
            row_inherited.child_with(self.styles.pools.computed(style), None, None, align);
        nodes.push(self.styles.node(&cell_inherited, style, false)?);
        nodes.push(self.styles.node(&cell_inherited, UNSTYLED, true)?);
        Ok(())
    }

    /// The width of column `col`; an invalid width is an `INVALID_VALUE`
    /// warning and the column is `auto`.
    fn column_width(
        &mut self,
        table: &TableNode,
        col: usize,
        path: &dyn Display,
    ) -> Result<ColumnWidth, Error> {
        let Some(width) = table
            .columns
            .get(col)
            .and_then(|column| column.width.as_ref())
        else {
            return Ok(ColumnWidth::Auto);
        };
        match self.parse_column_width(width) {
            Ok(width) => Ok(width),
            Err(message) => {
                let warning = Warning::new(WarningCode::InvalidValue, message);
                self.report(
                    warning,
                    "width",
                    &format_args!("{path}.columns[{col}].width"),
                )?;
                Ok(ColumnWidth::Auto)
            }
        }
    }

    fn parse_column_width(&self, width: &StyleLength) -> Result<ColumnWidth, String> {
        let text = match width {
            StyleLength::Points(points) if points.is_finite() && *points >= 0.0 => {
                return Ok(ColumnWidth::Length(Length::pt(*points)));
            }
            StyleLength::Points(points) => {
                return Err(format!("`{points}` is not a column width"));
            }
            StyleLength::Css(text) => text,
        };
        let theme = self.system.theme();
        let resolved = theme
            .substitute(text)
            .ok_or_else(|| format!("cannot resolve the variables in `{text}`"))?;
        let invalid = || {
            format!(
                "`{text}` is not a column width; use auto, a length such as 30mm, a percentage or 1fr"
            )
        };
        let tracks = parse_track_list(resolved.trim(), theme.units()).ok_or_else(invalid)?;
        let [Track::Breadth(breadth)] = tracks.as_slice() else {
            return Err(invalid());
        };
        Ok(match *breadth {
            TrackBreadth::Auto => ColumnWidth::Auto,
            TrackBreadth::MinContent => ColumnWidth::MinContent,
            TrackBreadth::MaxContent => ColumnWidth::MaxContent,
            TrackBreadth::Fr(fr) if fr.is_finite() && fr >= 0.0 => ColumnWidth::Fr(fr),
            // A `calc()` with a negative part such as `calc(50% - 10mm)` is a
            // width; layout widens a column that resolves below its content.
            TrackBreadth::Length(length) if length.is_finite() && !length.is_negative() => {
                ColumnWidth::Length(length)
            }
            TrackBreadth::Fr(_) | TrackBreadth::Length(_) => return Err(invalid()),
        })
    }
}

/// The table's cell classes, then the cell's own, so the cell's win.
fn joined<'a>(table: Option<&'a str>, cell: Option<&'a str>) -> Option<Cow<'a, str>> {
    match (table, cell) {
        (Some(table), Some(cell)) => Some(Cow::Owned(format!("{table} {cell}"))),
        (Some(only), None) | (None, Some(only)) => Some(Cow::Borrowed(only)),
        (None, None) => None,
    }
}

/// The column's inherited alignment unless the cell specifies its own.
fn column_align(table: &TableNode, col: usize) -> Option<TextAlign> {
    table.columns.get(col)?.align.map(TextAlign::from)
}
