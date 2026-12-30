//! Building table boxes: rows in visual order, cells with their grid
//! places, text boxes for `value` cells and the generated running-total
//! rows. Styles come in the order `style::document` pushed them.
//!
//! Data-driven tables build the same table box from their columns: the
//! header row from the `header`s, one row per body row with the cells read
//! from the columnar channel (or a column's custom cells), the totals row
//! with the grand totals, and element rows mixed in where `DataRows` puts
//! them. IR paths address body rows like element rows (`children[row]`),
//! or as `.rows[row]` when element rows take `children`; custom cells as
//! `.columns[col].cells[row]`, the header row as `.columns` and the totals
//! row as `.totals`.

mod data;

use std::borrow::Cow;

use super::sharing::ShapeReuse;
use super::{BoxChildren, BoxId, BoxKind, BoxTree, Builder, NodeRole, PendingPath, PendingText};
use crate::error::{Error, ErrorCode};
use crate::ir::{RowNode, RunningTotals, TableChild, TableNode};
use crate::layout::structure::BoxTag;
use crate::layout::table::{
    GeneratedCell, GeneratedRow, TableBox, TableCell, TableRow, Totals, align_factor,
};
use crate::navigation;
use crate::style::{ColumnWidth, NodeStyle, TableStyle};
use crate::table::{
    CellPlace, DataRows, Section, TableGrid, TotalsContent, TotalsRow, row_cells, sum_columns,
    totals_cells, value_text,
};

fn out_of_step() -> Error {
    Error::new(ErrorCode::Internal, "styles and IR nodes are out of step")
}

fn column_widths(style: &TableStyle, columns: usize) -> Box<[ColumnWidth]> {
    if style.columns.len() == columns {
        style.columns.clone()
    } else {
        vec![ColumnWidth::Auto; columns].into_boxed_slice()
    }
}

impl<'a> Builder<'a> {
    /// Builds the box of `table`, child `index` of `parent`, with its rows,
    /// cells and generated rows.
    pub(super) fn table<'s>(
        &mut self,
        parent: BoxId,
        index: usize,
        table: &TableNode,
        style: &NodeStyle,
        styles: &mut impl Iterator<Item = &'s NodeStyle>,
        lang: Option<&str>,
    ) -> Result<BoxId, Error> {
        let id = self.push(
            style,
            NodeRole::Table,
            Some(parent),
            index,
            BoxKind::Container,
        )?;
        self.markers(id, &table.markers, None);
        let lang = table.lang.as_deref().or(lang);
        let repeat_header = table
            .repeat_header
            .or(self.pools.computed(style.computed).repeat_header)
            .unwrap_or(true);
        let table_style = style
            .table
            .map(|id| self.pools.table(id))
            .ok_or_else(out_of_step)?;
        if table.rows.is_some() {
            let plan = DataRows::new(table);
            self.data_table(
                id,
                table,
                &plan,
                table_style,
                style.direction,
                repeat_header,
                styles,
                lang,
            )?;
            self.tree.collapse_borders(id);
            return Ok(id);
        }
        let grid = match table_style.grid.as_ref() {
            Some(grid) => Cow::Borrowed(grid),
            None => Cow::Owned(TableGrid::new(table)),
        };
        let columns = column_widths(table_style, grid.columns);
        let mut element_rows: Vec<Option<(BoxId, Vec<TableCell>)>> =
            Vec::with_capacity(table.children.len());
        for (row_index, TableChild::Row(row)) in table.children.iter().enumerate() {
            let places = grid.cells.get(row_index).map_or(&[][..], Vec::as_slice);
            let element = ElementRow {
                table_id: id,
                index: row_index,
                row,
            };
            let row = self.element_row(table, &element, places.iter().copied(), styles, lang)?;
            element_rows.push(Some(row));
        }
        let mut built = Built {
            table_id: id,
            styles,
            lang,
            rows: Vec::with_capacity(grid.rows.len()),
            cells: Vec::new(),
            has_hidden_rows: false,
            has_hidden_cells: false,
            has_row_span: false,
        };
        for place in &grid.rows {
            let (row_id, cells) = element_rows
                .get_mut(place.child)
                .and_then(Option::take)
                .ok_or_else(out_of_step)?;
            built.push_element_row(&self.tree, row_id, place.section, cells);
        }
        let totals = match &table.running_totals {
            Some(totals) => {
                let widest = sum_columns(table, grid.columns, built.values(&self.tree)).widest;
                Some(Box::new(self.totals(
                    id,
                    table,
                    totals,
                    &widest,
                    built.styles,
                    built.lang,
                )?))
            }
            None => None,
        };
        let node = self.tree.node_mut(id);
        node.children = built.rows.iter().map(|row| row.id).collect();
        node.kind = BoxKind::Table(Box::new(TableBox {
            columns,
            rows: built.rows.into_boxed_slice(),
            cells: built.cells.into_boxed_slice(),
            repeat_header,
            repeat_footer: table.repeat_footer != Some(false),
            totals,
            split_rows: table.split_rows == Some(true),
            has_hidden_rows: built.has_hidden_rows,
            has_hidden_cells: built.has_hidden_cells,
            has_row_span: built.has_row_span,
            row_gap: 0.0,
            borders: None,
        }));
        self.tree.collapse_borders(id);
        Ok(id)
    }

    /// Builds element row `row` with its cells at `places`.
    fn element_row<'s>(
        &mut self,
        table: &TableNode,
        element: &ElementRow<'_>,
        places: impl Iterator<Item = CellPlace>,
        styles: &mut impl Iterator<Item = &'s NodeStyle>,
        lang: Option<&str>,
    ) -> Result<(BoxId, Vec<TableCell>), Error> {
        let row = element.row;
        let row_style = styles.next().ok_or_else(out_of_step)?;
        let row_id = self.push(
            row_style,
            NodeRole::TablePart,
            Some(element.table_id),
            element.index,
            BoxKind::Container,
        )?;
        self.background(row_id, row.background, row_style)?;
        if let Some(nav) = navigation::of_part(row.dataset.as_ref()) {
            self.tree.node_mut(row_id).extras_mut().nav = Some(nav);
        }
        let mut cells = Vec::with_capacity(row.children.len());
        for ((cell_index, cell), place) in row_cells(row).enumerate().zip(places) {
            let cell_style = styles.next().ok_or_else(out_of_step)?;
            let cell_id = self.push(
                cell_style,
                NodeRole::TablePart,
                Some(row_id),
                cell_index,
                BoxKind::Container,
            )?;
            self.background(cell_id, cell.background, cell_style)?;
            self.box_notes(cell_id, &cell.notes)?;
            if let Some(nav) = navigation::of_part(cell.dataset.as_ref()) {
                self.tree.node_mut(cell_id).extras_mut().nav = Some(nav);
            }
            if self.tagged {
                self.tree.node_mut(cell_id).extras_mut().tag = Some(Box::new(BoxTag::cell(cell)));
            }
            let cell_lang = cell.lang.as_deref().or(lang);
            let format = table
                .columns
                .get(place.col)
                .and_then(|column| column.format.as_ref());
            if let Some(text) = value_text(cell, format) {
                let text_style = styles.next().ok_or_else(out_of_step)?;
                let text_id = self.text_box(
                    cell_id,
                    Cow::Owned(text),
                    text_style,
                    cell_lang,
                    ShapeReuse::Independent,
                )?;
                self.tree.node_mut(text_id).extras_mut().generated = Some(".value");
                self.tree.node_mut(cell_id).children = BoxChildren::One(text_id);
            } else {
                self.children(cell_id, &cell.children, styles, cell_lang)?;
            }
            cells.push(TableCell {
                id: cell_id,
                place,
                value: cell.value,
                align: self.cell_align(cell_style, row_style),
            });
        }
        self.tree.node_mut(row_id).children = cells.iter().map(|cell| cell.id).collect();
        Ok((row_id, cells))
    }

    /// The carried-forward and brought-forward rows, sized with the widest
    /// running sum each `sum` column reaches (`widest`, one per column).
    fn totals<'s>(
        &mut self,
        table_id: BoxId,
        table: &TableNode,
        totals: &RunningTotals,
        widest: &[Option<String>],
        styles: &mut impl Iterator<Item = &'s NodeStyle>,
        lang: Option<&str>,
    ) -> Result<Totals, Error> {
        let columns = widest.len();
        let plan = totals_cells(table, columns);
        let mut rows = Vec::with_capacity(2);
        for kind in TotalsRow::BOTH {
            let row_style = styles.next().ok_or_else(out_of_step)?;
            let row_id = self.push(
                row_style,
                NodeRole::TablePart,
                Some(table_id),
                0,
                BoxKind::Container,
            )?;
            self.tree.node_mut(row_id).extras_mut().generated = Some(".runningTotals");
            let mut cells = Vec::with_capacity(plan.len());
            for (index, cell) in plan.iter().enumerate() {
                let cell_style = styles.next().ok_or_else(out_of_step)?;
                let cell_id = self.push(
                    cell_style,
                    NodeRole::TablePart,
                    Some(row_id),
                    index,
                    BoxKind::Container,
                )?;
                let text_style = styles.next().ok_or_else(out_of_step)?;
                let text = match cell.content {
                    TotalsContent::Label => match kind {
                        TotalsRow::CarriedForward => totals.carry_forward_label.as_str(),
                        TotalsRow::BroughtForward => totals.brought_forward_label.as_str(),
                    },
                    TotalsContent::Sum => widest
                        .get(cell.col)
                        .and_then(Option::as_deref)
                        .unwrap_or(""),
                    TotalsContent::Empty => "",
                };
                let text_id = self.text_box(
                    cell_id,
                    Cow::Owned(text.to_owned()),
                    text_style,
                    lang,
                    ShapeReuse::Independent,
                )?;
                self.tree.node_mut(cell_id).children = BoxChildren::One(text_id);
                cells.push(GeneratedCell {
                    id: cell_id,
                    text: text_id,
                    col: cell.col,
                    col_span: cell.col_span,
                    content: cell.content,
                    align: self.cell_align(cell_style, row_style),
                });
            }
            self.tree.node_mut(row_id).children = cells.iter().map(|cell| cell.id).collect();
            rows.push(GeneratedRow {
                id: row_id,
                cells: cells.into_boxed_slice(),
            });
        }
        let brought = rows.pop().ok_or_else(out_of_step)?;
        let carried = rows.pop().ok_or_else(out_of_step)?;
        let column = |col: usize| table.columns.get(col);
        Ok(Totals {
            sum: (0..columns)
                .map(|col| column(col).is_some_and(|column| column.sum == Some(true)))
                .collect(),
            formats: (0..columns)
                .map(|col| column(col).and_then(|column| column.format.clone()))
                .collect(),
            carried,
            brought,
        })
    }

    /// The vertical alignment factor of a cell with `cell` style in a row
    /// with `row` style: the cell's `vertical-align`, else the row's.
    fn cell_align(&self, cell: &NodeStyle, row: &NodeStyle) -> f32 {
        align_factor(
            self.pools
                .computed(cell.computed)
                .vertical_align
                .or(self.pools.computed(row.computed).vertical_align),
        )
    }

    /// A text box with generated `text` as the only child of `parent`.
    fn text_box(
        &mut self,
        parent: BoxId,
        text: Cow<'a, str>,
        style: &NodeStyle,
        lang: Option<&str>,
        reuse: ShapeReuse,
    ) -> Result<BoxId, Error> {
        let Some(text_id) = style.text else {
            return Err(
                Error::new(ErrorCode::Internal, "text node without text style")
                    .at(self.tree.path(parent)),
            );
        };
        let leaf = self.text_leaf(text_id, lang);
        let leaf_index = self.tree.push_text(leaf)?;
        let id = self.push(
            style,
            NodeRole::Text,
            Some(parent),
            0,
            BoxKind::Text(leaf_index),
        )?;
        self.pending.push(PendingText {
            id,
            text,
            ends: None,
            reuse,
            at: PendingPath::Parent(parent),
        });
        Ok(id)
    }
}

/// An element row: child `index` of the table box `table_id`.
struct ElementRow<'a> {
    table_id: BoxId,
    index: usize,
    row: &'a RowNode,
}

/// Builds the rows and cells of a table in visual order, taking their
/// styles as the nodes are added.
struct Built<'a, Styles> {
    table_id: BoxId,
    styles: &'a mut Styles,
    lang: Option<&'a str>,
    rows: Vec<TableRow>,
    cells: Vec<TableCell>,
    has_hidden_rows: bool,
    has_hidden_cells: bool,
    has_row_span: bool,
}

impl<Styles> Built<'_, Styles> {
    /// The column and `value` of each body cell in visual order, which
    /// sums add; hidden rows and cells show none.
    fn values<'t>(&'t self, tree: &'t BoxTree) -> impl Iterator<Item = (usize, i64)> + 't {
        let check_rows = self.has_hidden_rows;
        let check_cells = self.has_hidden_cells;
        self.rows
            .iter()
            .filter(move |row| {
                row.section == Section::Body && (!check_rows || !tree.node(row.id).is_hidden())
            })
            .flat_map(|row| self.cells.get(row.cells.clone()).unwrap_or(&[]))
            .filter(move |cell| !check_cells || !tree.node(cell.id).is_hidden())
            .filter_map(|cell| Some((cell.place.col, cell.value?)))
    }

    /// Appends the element row `id` with its `cells`.
    fn push_element_row(
        &mut self,
        tree: &BoxTree,
        id: BoxId,
        section: Section,
        cells: Vec<TableCell>,
    ) {
        if tree.node(id).is_hidden() {
            self.has_hidden_rows = true;
        }
        for cell in &cells {
            if cell.place.row_span > 1 {
                self.has_row_span = true;
            }
            if tree.node(cell.id).is_hidden() {
                self.has_hidden_cells = true;
            }
        }
        let start = self.cells.len();
        self.cells.extend(cells);
        self.rows.push(TableRow {
            id,
            section,
            cells: start..self.cells.len(),
        });
    }

    /// Appends the generated row `id`, whose cells were pushed from `start`
    /// on, and returns those cells' boxes: the row box's children.
    fn finish_row(&mut self, id: BoxId, section: Section, start: usize) -> BoxChildren {
        let cells = start..self.cells.len();
        let children: BoxChildren = self
            .cells
            .get(cells.clone())
            .unwrap_or(&[])
            .iter()
            .map(|cell| cell.id)
            .collect();
        self.rows.push(TableRow { id, section, cells });
        children
    }
}
