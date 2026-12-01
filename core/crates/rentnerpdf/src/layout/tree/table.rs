//! Building table boxes: rows in visual order, cells with their grid
//! places, text boxes for `value` cells and the generated running-total
//! rows. Styles come in the order `style::document` pushed them.

use super::{BoxId, BoxKind, Builder, NodeRole};
use crate::error::{Error, ErrorCode};
use crate::ir::{RunningTotals, TableChild, TableNode};
use crate::layout::table::{
    GeneratedCell, GeneratedRow, TableBox, TableCell, TableRow, Totals, align_factor,
};
use crate::layout::text::TextLeaf;
use crate::style::{ColumnWidth, NodeStyle};
use crate::table::{
    TableGrid, TotalsContent, TotalsRow, row_cells, totals_cells, value_text, widest_sums,
};

fn out_of_step() -> Error {
    Error::new(ErrorCode::Internal, "styles and IR nodes are out of step")
}

impl Builder<'_> {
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
            NodeRole::Container,
            Some(parent),
            index,
            BoxKind::Container,
        )?;
        let lang = table.lang.as_deref().or(lang);
        let grid = TableGrid::new(table);
        let columns: Box<[ColumnWidth]> = match &style.table {
            Some(table_style) if table_style.columns.len() == grid.columns => {
                table_style.columns.clone()
            }
            _ => vec![ColumnWidth::Auto; grid.columns].into_boxed_slice(),
        };
        let mut built: Vec<Option<(BoxId, Vec<TableCell>)>> =
            Vec::with_capacity(table.children.len());
        for (row_index, TableChild::Row(row)) in table.children.iter().enumerate() {
            let row_style = styles.next().ok_or_else(out_of_step)?;
            let row_id = self.push(
                row_style,
                NodeRole::TablePart,
                Some(id),
                row_index,
                BoxKind::Container,
            )?;
            let places = grid.cells.get(row_index).map_or(&[][..], Vec::as_slice);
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
                let cell_lang = cell.lang.as_deref().or(lang);
                let format = table
                    .columns
                    .get(place.col)
                    .and_then(|column| column.format.as_ref());
                if let Some(text) = value_text(cell, format) {
                    let text_style = styles.next().ok_or_else(out_of_step)?;
                    let text_id = self.text_box(cell_id, &text, text_style, cell_lang)?;
                    self.tree.node_mut(text_id).generated = Some(".value");
                    self.tree.node_mut(cell_id).children = vec![text_id];
                } else {
                    self.children(cell_id, &cell.children, styles, cell_lang)?;
                }
                let align = cell_style
                    .computed
                    .vertical_align
                    .or(row_style.computed.vertical_align);
                cells.push(TableCell {
                    id: cell_id,
                    place: *place,
                    value: cell.value,
                    align: align_factor(align),
                });
            }
            self.tree.node_mut(row_id).children = cells.iter().map(|cell| cell.id).collect();
            built.push(Some((row_id, cells)));
        }
        let mut rows = Vec::with_capacity(grid.rows.len());
        let mut all_cells = Vec::new();
        for place in &grid.rows {
            let (row_id, cells) = built
                .get_mut(place.child)
                .and_then(Option::take)
                .ok_or_else(out_of_step)?;
            let start = all_cells.len();
            all_cells.extend(cells);
            rows.push(TableRow {
                id: row_id,
                section: place.section,
                cells: start..all_cells.len(),
            });
        }
        let totals = match &table.running_totals {
            Some(totals) => Some(Box::new(
                self.totals(id, table, totals, &grid, styles, lang)?,
            )),
            None => None,
        };
        let node = self.tree.node_mut(id);
        node.children = rows.iter().map(|row| row.id).collect();
        node.kind = BoxKind::Table(Box::new(TableBox {
            columns,
            rows: rows.into_boxed_slice(),
            cells: all_cells.into_boxed_slice(),
            repeat_header: table.repeat_header != Some(false),
            repeat_footer: table.repeat_footer != Some(false),
            totals,
            row_gap: 0.0,
        }));
        Ok(id)
    }

    /// The carried-forward and brought-forward rows, sized with the widest
    /// running sum each `sum` column reaches.
    fn totals<'s>(
        &mut self,
        table_id: BoxId,
        table: &TableNode,
        totals: &RunningTotals,
        grid: &TableGrid,
        styles: &mut impl Iterator<Item = &'s NodeStyle>,
        lang: Option<&str>,
    ) -> Result<Totals, Error> {
        let plan = totals_cells(table, grid.columns);
        let widest = widest_sums(table, grid);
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
            self.tree.node_mut(row_id).generated = Some(".runningTotals");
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
                let text_id = self.text_box(cell_id, text, text_style, lang)?;
                self.tree.node_mut(cell_id).children = vec![text_id];
                let align = cell_style
                    .computed
                    .vertical_align
                    .or(row_style.computed.vertical_align);
                cells.push(GeneratedCell {
                    id: cell_id,
                    text: text_id,
                    col: cell.col,
                    col_span: cell.col_span,
                    content: cell.content,
                    align: align_factor(align),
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
            sum: (0..grid.columns)
                .map(|col| column(col).is_some_and(|column| column.sum == Some(true)))
                .collect(),
            formats: (0..grid.columns)
                .map(|col| column(col).and_then(|column| column.format.clone()))
                .collect(),
            carried,
            brought,
        })
    }

    /// A text box with generated `text` as the only child of `parent`.
    fn text_box(
        &mut self,
        parent: BoxId,
        text: &str,
        style: &NodeStyle,
        lang: Option<&str>,
    ) -> Result<BoxId, Error> {
        let leaf = match &style.text {
            Some(text_style) => {
                TextLeaf::new(&mut self.typesetter, self.fonts, text, text_style, lang)
            }
            None => Err(Error::new(
                ErrorCode::Internal,
                "text node without text style",
            )),
        }
        .map_err(|error| error.at(self.tree.path(parent)))?;
        self.push(
            style,
            NodeRole::Text,
            Some(parent),
            0,
            BoxKind::Text(Box::new(leaf)),
        )
    }
}
