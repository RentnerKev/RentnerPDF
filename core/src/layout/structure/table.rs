//! Tables in one logical grid per table, even when their rows span pages.

use super::super::table::TableBox;
use super::super::tree::{BoxId, BoxNode, BoxTree};
use super::{Builder, Scope};
use crate::display::{Element, ElementKind, Kid};
use crate::ir::HeaderScope;
use crate::table::{CellPlace, Section};
use crate::tagging::Role;

impl<'t> Builder<'t> {
    pub(super) fn table(&mut self, table: &TableBox, scope: Scope<'t>, out: &mut Vec<Kid>) {
        let element = self.push(ElementKind::Table, scope.element_lang(), None);
        let inner = scope.inside(false);
        let columns = table.columns.len();
        let visible = visible_rows(table, self.tree);
        let explicit = needs_headers(table, self.tree, &visible);
        let mut associations = Vec::new();
        // Per column, the original row index at which its span ends.
        let mut covered = vec![0; columns];
        let mut groups = Vec::new();
        let mut group: Option<(Section, Vec<Kid>)> = None;
        for (index, row) in table.rows.iter().enumerate() {
            if visible[index] == visible[index + 1] {
                continue;
            }
            if group
                .as_ref()
                .is_some_and(|(section, _)| *section != row.section)
                && let Some((section, kids)) = group.take()
            {
                groups.push(self.element(section_kind(section), None, None, kids));
            }
            let mut cells = table.row_cells(row).iter().peekable();
            let mut kids = Vec::with_capacity(columns);
            let mut col = 0;
            while col < columns {
                if let Some(cell) = cells.next_if(|cell| cell.place.col <= col) {
                    let span = cell.place.col_span.max(1);
                    let until = (index + cell.place.row_span.max(1)).min(table.rows.len());
                    for slot in covered.iter_mut().skip(col).take(span) {
                        *slot = until;
                    }
                    let place = CellPlace {
                        row: visible[index],
                        col,
                        row_span: visible[until] - visible[index],
                        col_span: span,
                    };
                    let node = self.tree.node(cell.id);
                    if !self.tree.shows_anything(cell.id) {
                        kids.push(self.element(data_cell(place), None, None, Vec::new()));
                    } else {
                        let header = header_scope(node, row.section);
                        let id = self.cell(cell.id, place, inner, header, explicit);
                        if explicit {
                            associations.push(Cell { id, place, header });
                        }
                        kids.push(Kid::Element(id));
                    }
                    col += span;
                } else {
                    if covered[col] <= index {
                        let place = CellPlace {
                            row: visible[index],
                            col,
                            row_span: 1,
                            col_span: 1,
                        };
                        kids.push(self.element(data_cell(place), None, None, Vec::new()));
                    }
                    col += 1;
                }
            }
            let tr = self.element(ElementKind::TableRow, None, None, kids);
            group
                .get_or_insert_with(|| (row.section, Vec::new()))
                .1
                .push(tr);
        }
        if let Some((section, kids)) = group {
            groups.push(self.element(section_kind(section), None, None, kids));
        }
        if explicit {
            associate(
                &mut self.elements,
                &associations,
                visible[table.rows.len()],
                columns,
            );
        }
        self.set_kids(element, groups);
        out.push(Kid::Element(element));
    }

    fn cell(
        &mut self,
        id: BoxId,
        place: CellPlace,
        scope: Scope<'t>,
        header: Option<HeaderScope>,
        explicit: bool,
    ) -> usize {
        let tag = self.tree.node(id).tag();
        let kind = match header {
            Some(scope) => ElementKind::HeaderCell {
                scope,
                row_span: place.row_span as u32,
                col_span: place.col_span as u32,
                has_id: explicit,
                headers: None,
            },
            None => data_cell(place),
        };
        let scope = Scope {
            lang: tag.and_then(|tag| tag.lang.as_deref()).or(scope.lang),
            ..scope
        };
        let cell = self.push(kind, scope.element_lang(), None);
        let mut kids = Vec::new();
        self.transparent(id, scope.inside(true), &mut kids);
        self.set_kids(cell, kids);
        cell
    }
}

/// Prefix count of rows that contribute tags. Removing a hidden or invisible
/// row also shortens the row spans that cross it.
fn visible_rows(table: &TableBox, tree: &BoxTree) -> Vec<usize> {
    let mut visible = Vec::with_capacity(table.rows.len() + 1);
    visible.push(0);
    let mut count = 0;
    for row in &table.rows {
        count += usize::from(tree.shows_anything(row.id));
        visible.push(count);
    }
    visible
}

fn header_scope(node: &BoxNode, section: Section) -> Option<HeaderScope> {
    let tag = node.tag();
    let header = match tag.map(|tag| tag.role) {
        Some(Role::HeaderCell) => true,
        Some(Role::DataCell) => false,
        _ => section == Section::Header,
    };
    header.then(|| {
        tag.and_then(|tag| tag.scope).unwrap_or(match section {
            Section::Header => HeaderScope::Col,
            Section::Body | Section::Footer => HeaderScope::Row,
        })
    })
}

/// Scope is sufficient for regular tables. Use explicit associations for
/// multiple header levels or spans in the visible grid.
fn needs_headers(table: &TableBox, tree: &BoxTree, visible: &[usize]) -> bool {
    let mut head_rows = 0;
    for (index, row) in table.rows.iter().enumerate() {
        let node = tree.node(row.id);
        if !tree.shows_anything(row.id) || node.generated() == Some(".totals") {
            continue;
        }
        if row.section == Section::Header {
            head_rows += 1;
        }
        if head_rows > 1
            || table.row_cells(row).iter().any(|cell| {
                let until = (index + cell.place.row_span).min(table.rows.len());
                tree.shows_anything(cell.id)
                    && (visible[until] - visible[index] > 1 || cell.place.col_span > 1)
            })
        {
            return true;
        }
    }
    false
}

fn data_cell(place: CellPlace) -> ElementKind {
    ElementKind::DataCell {
        row_span: place.row_span as u32,
        col_span: place.col_span as u32,
        headers: None,
    }
}

struct Cell {
    id: usize,
    place: CellPlace,
    header: Option<HeaderScope>,
}

/// Index the visible headers by the rows or columns they cover. A row
/// header applies to cells to its right, and a column header to cells
/// below it. A spanned cell can intersect more than one scoped header.
fn associate(elements: &mut [Element], cells: &[Cell], rows: usize, columns: usize) {
    let mut row_headers = vec![Vec::new(); rows];
    let mut col_headers = vec![Vec::new(); columns];
    for cell in cells {
        let CellPlace {
            row,
            col,
            row_span,
            col_span,
        } = cell.place;
        if matches!(cell.header, Some(HeaderScope::Row | HeaderScope::Both)) {
            for headers in row_headers.iter_mut().skip(row).take(row_span) {
                headers.push((col + col_span, cell.id));
            }
        }
        if matches!(cell.header, Some(HeaderScope::Col | HeaderScope::Both)) {
            for headers in col_headers.iter_mut().skip(col).take(col_span) {
                headers.push((row + row_span, cell.id));
            }
        }
    }
    for headers in row_headers.iter_mut().chain(&mut col_headers) {
        headers.sort_unstable();
    }
    for cell in cells {
        let CellPlace {
            row,
            col,
            row_span,
            col_span,
        } = cell.place;
        let mut ids = Vec::new();
        for headers in row_headers.iter().skip(row).take(row_span) {
            ids.extend(
                headers
                    .iter()
                    .take_while(|(end, _)| *end <= col)
                    .map(|(_, id)| *id),
            );
        }
        for headers in col_headers.iter().skip(col).take(col_span) {
            ids.extend(
                headers
                    .iter()
                    .take_while(|(end, _)| *end <= row)
                    .map(|(_, id)| *id),
            );
        }
        if !ids.is_empty() {
            ids.sort_unstable();
            ids.dedup();
            match &mut elements[cell.id].kind {
                ElementKind::HeaderCell { headers, .. } | ElementKind::DataCell { headers, .. } => {
                    *headers = Some(ids.into_boxed_slice());
                }
                _ => {}
            }
        }
    }
}

fn section_kind(section: Section) -> ElementKind {
    match section {
        Section::Header => ElementKind::TableHead,
        Section::Body => ElementKind::TableBody,
        Section::Footer => ElementKind::TableFoot,
    }
}
