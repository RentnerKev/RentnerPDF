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

use std::borrow::Cow;
use std::sync::Arc;

use super::{
    BoxChildren, BoxId, BoxKind, BoxTree, Builder, CUSTOM_CELL, DATA_ROW, NodeRole, PendingPath,
    PendingText, PreparedBox, ShapeReuse,
};
use crate::display::Fill;
use crate::error::{Error, ErrorCode};
use crate::ir::{CellNode, RowChild, RowNode, RunningTotals, TableChild, TableColumn, TableNode};
use crate::layout::box_style::Display;
use crate::layout::paint_style::fill;
use crate::layout::structure::BoxTag;
use crate::layout::table::{
    GeneratedCell, GeneratedRow, TableBox, TableCell, TableRow, Totals, align_factor,
};
use crate::layout::text::{DecorationLine, PreparedParagraph, TextLeaf, decoration_lines};
use crate::navigation;
use crate::style::{ColumnWidth, Direction, NodeContext, NodeStyle, TableStyle};
use crate::table::{
    CellPlace, DataRow, DataRows, Section, TableGrid, TotalsContent, TotalsRow, data_row_places,
    format_value, row_cells, sum_columns, totals_cells, value_text,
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
            NodeRole::Container,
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
        }));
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

/// Pre-resolved row, cell and text styles for one `TableStyle` body variant.
struct PreparedDataRow {
    row: PreparedBox,
    row_hidden: bool,
    row_vertical_align: Option<crate::style::VerticalAlign>,
    cells: Vec<PreparedDataCell>,
    any_cell_hidden: bool,
}

struct PreparedDataCell {
    cell: PreparedBox,
    align: f32,
    text_node: PreparedBox,
    paragraph: Arc<PreparedParagraph>,
    fill: Fill,
    decorations: Option<Box<[DecorationLine]>>,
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

impl<'a> Builder<'a> {
    fn prepare_data_row(
        &mut self,
        shared: &[NodeStyle],
        columns: usize,
        lang: Option<&str>,
    ) -> Result<PreparedDataRow, Error> {
        let row_style = shared.first().ok_or_else(out_of_step)?;
        let row = self.prepare_box(row_style, NodeRole::TablePart);
        let row_hidden = row.style.display == Display::None;
        let row_vertical_align = self.pools.computed(row_style.computed).vertical_align;
        let mut cells = Vec::with_capacity(columns);
        let mut any_cell_hidden = false;
        for col in 0..columns {
            let cell_style = shared.get(1 + 2 * col).ok_or_else(out_of_step)?;
            let text_style = shared.get(2 + 2 * col).ok_or_else(out_of_step)?;
            let cell = self.prepare_box(cell_style, NodeRole::TablePart);
            if cell.style.display == Display::None {
                any_cell_hidden = true;
            }
            let text_node = self.prepare_box(text_style, NodeRole::Text);
            let text_id = text_style
                .text
                .ok_or_else(|| Error::new(ErrorCode::Internal, "text node without text style"))?;
            let paragraph = self.prepared_paragraph(text_id, lang);
            let resolved_text = self.pools.text(text_id);
            let decorations = decoration_lines(
                &resolved_text.decorations,
                &paragraph.style,
                self.fonts,
                &paragraph.chain,
            );
            cells.push(PreparedDataCell {
                cell,
                align: self.cell_align(cell_style, row_style),
                text_node,
                paragraph,
                fill: fill(resolved_text.color),
                decorations,
            });
        }
        Ok(PreparedDataRow {
            row,
            row_hidden,
            row_vertical_align,
            cells,
            any_cell_hidden,
        })
    }

    /// Builds the rows of the data table `table` (box `id`) and makes it a
    /// table box; see the module documentation.
    #[allow(clippy::too_many_arguments)]
    fn data_table<'s>(
        &mut self,
        id: BoxId,
        table: &TableNode,
        plan: &DataRows,
        table_style: &TableStyle,
        direction: Direction,
        repeat_header: bool,
        styles: &mut impl Iterator<Item = &'s NodeStyle>,
        lang: Option<&str>,
    ) -> Result<(), Error> {
        let assets = self.assets;
        let channel = assets.channel();
        let count = table.columns.len();
        let body = table
            .rows
            .and_then(|rows| usize::try_from(rows).ok())
            .unwrap_or(0);
        // Reserve arena storage up front so large data tables avoid repeated
        // reallocations and fragmentation (especially in WebAssembly).
        let estimated_boxes = body
            .saturating_add(2)
            .saturating_mul(1_usize.saturating_add(count.saturating_mul(2)))
            .min(self.text.limits.max_nodes);
        self.tree.nodes.reserve(estimated_boxes);
        let estimated_pending = body
            .saturating_add(2)
            .saturating_mul(count)
            .min(self.text.limits.max_nodes);
        self.pending.reserve(estimated_pending);
        self.tree.texts.reserve(estimated_pending);
        let has_custom_cells = table.columns.iter().any(|column| !column.cells.is_empty());
        let prepared_variants: Vec<PreparedDataRow> = table_style
            .body_style_variants()
            .map(|variant| self.prepare_data_row(variant, count, lang))
            .collect::<Result<Vec<_>, _>>()?;
        let mut built = Built {
            table_id: id,
            styles,
            lang,
            rows: Vec::with_capacity(body.saturating_add(2)),
            cells: Vec::with_capacity(body.saturating_add(2).saturating_mul(count)),
            has_hidden_rows: false,
            has_hidden_cells: false,
            has_row_span: false,
        };
        // Summed once the body rows are built, which come before the footer.
        let mut sums = None;
        // Element rows take `children[index]`; data rows move aside.
        let elements = plan.has_elements();
        for place in plan.iter() {
            match place.row {
                DataRow::Element(child) => {
                    let Some(TableChild::Row(row)) = table.children.get(child) else {
                        return Err(out_of_step());
                    };
                    let element = ElementRow {
                        table_id: id,
                        index: child,
                        row,
                    };
                    let visual = built.rows.len();
                    let (row_id, cells) = self.element_row(
                        table,
                        &element,
                        data_row_places(row, visual),
                        built.styles,
                        built.lang,
                    )?;
                    built.push_element_row(&self.tree, row_id, place.section, cells);
                }
                DataRow::Header => {
                    let headers = table
                        .columns
                        .iter()
                        .map(|column| Cow::Owned(column.header.clone().unwrap_or_default()));
                    let row = self.data_row(0, Section::Header, headers, None, &mut built)?;
                    self.tree.node_mut(row).extras_mut().generated = Some(".columns");
                }
                DataRow::Data(row) => {
                    let texts = table
                        .columns
                        .iter()
                        .map(|column| cell_text(column, row, channel));
                    let context =
                        NodeContext::new(place.index_in_section, place.section_len, direction);
                    let variant_index = table_style
                        .body_style_index(&context)
                        .ok_or_else(out_of_step)?;
                    let prepared = &prepared_variants[variant_index];
                    let row_id = self.data_row(
                        row,
                        Section::Body,
                        texts,
                        Some((table, prepared, has_custom_cells)),
                        &mut built,
                    )?;
                    if elements {
                        self.tree.node_mut(row_id).extras_mut().generated = Some(DATA_ROW);
                    }
                    // The values of `sum` columns feed the running totals.
                    let cells = built.rows.last().map_or(0..0, |last| last.cells.clone());
                    for (cell, column) in built
                        .cells
                        .get_mut(cells)
                        .unwrap_or(&mut [])
                        .iter_mut()
                        .zip(&table.columns)
                    {
                        cell.value = column.values.and_then(|range| channel.value(range, row));
                    }
                }
                DataRow::Totals => {
                    if let Some(totals) = &table.totals {
                        let sums = sums.get_or_insert_with(|| {
                            sum_columns(table, plan.columns(), built.values(&self.tree))
                        });
                        let label = totals.label.as_deref();
                        let totals = (label, sums.totals.as_slice());
                        self.data_totals(table, plan.columns(), totals, &mut built)?;
                    }
                }
            }
        }
        let totals = match &table.running_totals {
            Some(totals) => {
                // One entry per column of the grid, which element rows may widen.
                let widest = sums
                    .unwrap_or_else(|| sum_columns(table, plan.columns(), built.values(&self.tree)))
                    .widest;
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
            columns: column_widths(table_style, plan.columns()),
            rows: built.rows.into_boxed_slice(),
            cells: built.cells.into_boxed_slice(),
            repeat_header,
            // The totals row holds the grand totals: once, unless asked.
            repeat_footer: table.repeat_footer == Some(true),
            totals,
            split_rows: table.split_rows == Some(true),
            has_hidden_rows: built.has_hidden_rows,
            has_hidden_cells: built.has_hidden_cells,
            has_row_span: built.has_row_span,
            row_gap: 0.0,
        }));
        Ok(())
    }

    /// One row of a data table with a cell per column showing `texts`, or
    /// a body row's custom cell of the column in `custom`; `index` is the
    /// body row.
    fn data_row<'s>(
        &mut self,
        index: usize,
        section: Section,
        texts: impl Iterator<Item = Cow<'a, str>>,
        body: Option<(&TableNode, &PreparedDataRow, bool)>,
        built: &mut Built<'_, impl Iterator<Item = &'s NodeStyle>>,
    ) -> Result<BoxId, Error> {
        let (row_id, header_row_style) = match body {
            Some((_, prepared, _)) => {
                if prepared.row_hidden {
                    built.has_hidden_rows = true;
                }
                let id = self.push_prepared(
                    &prepared.row,
                    Some(built.table_id),
                    index,
                    BoxKind::Container,
                )?;
                (id, None)
            }
            None => {
                let row_style = built.styles.next().ok_or_else(out_of_step)?;
                let id = self.push(
                    row_style,
                    NodeRole::TablePart,
                    Some(built.table_id),
                    index,
                    BoxKind::Container,
                )?;
                if self.tree.node(id).is_hidden() {
                    built.has_hidden_rows = true;
                }
                (id, Some(row_style))
            }
        };
        let visual = built.rows.len();
        let start = built.cells.len();
        if let Some((_, prepared, false)) = body {
            if prepared.any_cell_hidden {
                built.has_hidden_cells = true;
            }
            for (col, (text, cell)) in texts.zip(&prepared.cells).enumerate() {
                let cell_id =
                    self.push_prepared(&cell.cell, Some(row_id), col, BoxKind::Container)?;
                if !text.is_empty() {
                    let leaf = TextLeaf::unshaped_from_parts(
                        Arc::clone(&cell.paragraph),
                        cell.fill,
                        cell.decorations.clone(),
                    );
                    let leaf_index = self.tree.push_text(leaf)?;
                    let text_id = self.push_prepared(
                        &cell.text_node,
                        Some(cell_id),
                        0,
                        BoxKind::Text(leaf_index),
                    )?;
                    self.pending.push(PendingText {
                        id: text_id,
                        text,
                        ends: None,
                        reuse: ShapeReuse::GeneratedCell,
                        at: PendingPath::Parent(cell_id),
                    });
                    self.tree.node_mut(cell_id).children = BoxChildren::One(text_id);
                }
                built.cells.push(TableCell {
                    id: cell_id,
                    place: CellPlace {
                        row: visual,
                        col,
                        row_span: 1,
                        col_span: 1,
                    },
                    value: None,
                    align: cell.align,
                });
            }
            self.tree.node_mut(row_id).children = built.finish_row(row_id, section, start);
            return Ok(row_id);
        }
        for (col, text) in texts.enumerate() {
            let custom_cell = body
                .and_then(|(table, _, _)| table.columns.get(col))
                .and_then(|column| column.cells.get(index))
                .map(|RowChild::Cell(cell)| cell);
            let prepared_cell = body
                .filter(|_| custom_cell.is_none())
                .and_then(|(_, prepared, _)| prepared.cells.get(col));
            let (cell_id, align) = match prepared_cell {
                Some(cell) => {
                    if cell.cell.style.display == Display::None {
                        built.has_hidden_cells = true;
                    }
                    let id =
                        self.push_prepared(&cell.cell, Some(row_id), col, BoxKind::Container)?;
                    (id, cell.align)
                }
                None => {
                    let cell_style = built.styles.next().ok_or_else(out_of_step)?;
                    let id = self.push(
                        cell_style,
                        NodeRole::TablePart,
                        Some(row_id),
                        col,
                        BoxKind::Container,
                    )?;
                    if self.tree.node(id).is_hidden() {
                        built.has_hidden_cells = true;
                    }
                    let align = match (header_row_style, body) {
                        (Some(row_style), _) => self.cell_align(cell_style, row_style),
                        (None, Some((_, prepared, _))) => align_factor(
                            self.pools
                                .computed(cell_style.computed)
                                .vertical_align
                                .or(prepared.row_vertical_align),
                        ),
                        (None, None) => {
                            align_factor(self.pools.computed(cell_style.computed).vertical_align)
                        }
                    };
                    (id, align)
                }
            };
            if let Some(cell) = custom_cell {
                let extras = self.tree.node_mut(cell_id).extras_mut();
                extras.generated = Some(CUSTOM_CELL);
                extras.nav = navigation::of_part(cell.dataset.as_ref());
                if self.tagged {
                    extras.tag = Some(Box::new(BoxTag::cell(cell)));
                }
            }
            let lang = custom_cell
                .and_then(|cell: &CellNode| cell.lang.as_deref())
                .or(built.lang);
            if let Some(cell) = custom_cell.filter(|cell| !cell.children.is_empty()) {
                self.children(cell_id, &cell.children, built.styles, lang)?;
            } else if let Some(cell) = prepared_cell {
                // Empty cells have no line box, like an empty HTML cell.
                if !text.is_empty() {
                    let leaf = TextLeaf::unshaped_from_parts(
                        Arc::clone(&cell.paragraph),
                        cell.fill,
                        cell.decorations.clone(),
                    );
                    let leaf_index = self.tree.push_text(leaf)?;
                    let text_id = self.push_prepared(
                        &cell.text_node,
                        Some(cell_id),
                        0,
                        BoxKind::Text(leaf_index),
                    )?;
                    self.pending.push(PendingText {
                        id: text_id,
                        text,
                        ends: None,
                        reuse: ShapeReuse::GeneratedCell,
                        at: PendingPath::Parent(cell_id),
                    });
                    self.tree.node_mut(cell_id).children = BoxChildren::One(text_id);
                }
            } else {
                let text_style = built.styles.next().ok_or_else(out_of_step)?;
                // Empty cells have no line box, like an empty HTML cell.
                if !text.is_empty() {
                    let text_id =
                        self.text_box(cell_id, text, text_style, lang, ShapeReuse::Independent)?;
                    self.tree.node_mut(cell_id).children = BoxChildren::One(text_id);
                }
            }
            built.cells.push(TableCell {
                id: cell_id,
                place: CellPlace {
                    row: visual,
                    col,
                    row_span: 1,
                    col_span: 1,
                },
                value: None,
                align,
            });
        }
        self.tree.node_mut(row_id).children = built.finish_row(row_id, section, start);
        Ok(row_id)
    }

    /// The totals row, in the footer section: the label over the columns
    /// before the first `sum` column, then the grand total of each `sum`
    /// column.
    fn data_totals<'s>(
        &mut self,
        table: &TableNode,
        columns: usize,
        (label, totals): (Option<&str>, &[i128]),
        built: &mut Built<'_, impl Iterator<Item = &'s NodeStyle>>,
    ) -> Result<(), Error> {
        let plan = totals_cells(table, columns);
        let row_style = built.styles.next().ok_or_else(out_of_step)?;
        let row_id = self.push(
            row_style,
            NodeRole::TablePart,
            Some(built.table_id),
            0,
            BoxKind::Container,
        )?;
        if self.tree.node(row_id).is_hidden() {
            built.has_hidden_rows = true;
        }
        self.tree.node_mut(row_id).extras_mut().generated = Some(".totals");
        let visual = built.rows.len();
        let start = built.cells.len();
        for (index, cell) in plan.iter().enumerate() {
            let cell_style = built.styles.next().ok_or_else(out_of_step)?;
            let text_style = built.styles.next().ok_or_else(out_of_step)?;
            let cell_id = self.push(
                cell_style,
                NodeRole::TablePart,
                Some(row_id),
                index,
                BoxKind::Container,
            )?;
            if self.tree.node(cell_id).is_hidden() {
                built.has_hidden_cells = true;
            }
            let text = match cell.content {
                TotalsContent::Label => label.unwrap_or("").to_owned(),
                TotalsContent::Sum => format_value(
                    totals.get(cell.col).copied().unwrap_or(0),
                    table
                        .columns
                        .get(cell.col)
                        .and_then(|column| column.format.as_ref()),
                ),
                TotalsContent::Empty => String::new(),
            };
            if !text.is_empty() {
                let text_id = self.text_box(
                    cell_id,
                    Cow::Owned(text),
                    text_style,
                    built.lang,
                    ShapeReuse::Independent,
                )?;
                self.tree.node_mut(cell_id).children = BoxChildren::One(text_id);
            }
            built.cells.push(TableCell {
                id: cell_id,
                place: CellPlace {
                    row: visual,
                    col: cell.col,
                    row_span: 1,
                    col_span: cell.col_span,
                },
                value: None,
                align: self.cell_align(cell_style, row_style),
            });
        }
        self.tree.node_mut(row_id).children = built.finish_row(row_id, Section::Footer, start);
        Ok(())
    }
}

/// What body cell `row` of `column` shows: its text, or its value in the
/// column's format.
fn cell_text<'c>(
    column: &TableColumn,
    row: usize,
    channel: &'c crate::channel::Channel<'c>,
) -> Cow<'c, str> {
    if let Some(range) = column.text {
        return Cow::Borrowed(channel.text(range, row));
    }
    match column.values.and_then(|range| channel.value(range, row)) {
        Some(value) => Cow::Owned(format_value(i128::from(value), column.format.as_ref())),
        None => Cow::Borrowed(""),
    }
}
