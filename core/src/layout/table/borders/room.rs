//! The room for the lines of a table with collapsed borders. As in browsers,
//! a cell keeps half of its widest line on each side, and so does the table.
//! Rows take no room, and the padding of the table and of its rows and the
//! gaps between them do not apply.

use std::collections::HashMap;
use std::rc::Rc;

use super::{
    BOTTOM, CollapsedBorders, GridRow, GridRows, LEFT, Neighbor, RIGHT, Specified, TOP, TableBox,
};
use crate::layout::box_style::{BoxStyle, Dimension};
use crate::layout::geometry::{Rect, Size};
use crate::layout::paint_style::Decoration;
use crate::layout::tree::{BoxId, BoxKind, BoxNode, BoxTree};
use crate::table::Section;

/// The widest line on each side of the table and of its cells.
struct Widths {
    table: [f32; 4],
    cells: Box<[[f32; 4]]>,
}

impl Widths {
    fn widen(&mut self, cell: Option<usize>, side: usize, width: f32) {
        if let Some(cell) = cell.and_then(|cell| self.cells.get_mut(cell)) {
            cell[side] = cell[side].max(width);
        }
    }

    /// Adds the lines between the cells of `row`.
    fn add_row(&mut self, grid: &GridRows<'_>, row: &GridRow) {
        for column in 0..=grid.columns() {
            let width = grid.vertical(row, column).map_or(0.0, |line| line.width);
            match column.checked_sub(1) {
                Some(left) => self.widen(row.cells[left], RIGHT, width),
                None => self.table[LEFT] = self.table[LEFT].max(width),
            }
            match row.cells.get(column) {
                Some(&right) => self.widen(right, LEFT, width),
                None => self.table[RIGHT] = self.table[RIGHT].max(width),
            }
        }
    }

    /// Adds the lines between `above` and `below` to the cells on the given
    /// `sides` of them, and returns the width of the widest one.
    fn add_lines(
        &mut self,
        grid: &GridRows<'_>,
        above: Neighbor<'_>,
        below: Neighbor<'_>,
        sides: &[usize],
    ) -> f32 {
        let mut widest = 0.0_f32;
        for column in 0..grid.columns() {
            let line = grid.horizontal(above, below, column);
            let width = line.map_or(0.0, |line| line.width);
            widest = widest.max(width);
            for &side in sides {
                match if side == BOTTOM { above } else { below } {
                    Neighbor::Row(row) => self.widen(row.cells[column], side, width),
                    Neighbor::Edge => {
                        let side = TOP + BOTTOM - side;
                        self.table[side] = self.table[side].max(width);
                    }
                    Neighbor::Open => {}
                }
            }
        }
        widest
    }

    /// Adds the lines between `row`, one of `section`, and the generated
    /// rows that can be next to it. Only those rows take room for them:
    /// otherwise, every row of the body would be taller for a line that is
    /// next to at most two of them on a page.
    fn add_generated(
        &mut self,
        grid: &GridRows<'_>,
        [carried, brought]: &[GridRow; 2],
        row: &GridRow,
        section: Section,
    ) {
        let [carried, brought, row] = [carried, brought, row].map(Neighbor::Row);
        match section {
            Section::Header => {
                self.add_lines(grid, row, brought, &[TOP]);
            }
            Section::Body => {
                self.add_lines(grid, row, carried, &[TOP]);
                self.add_lines(grid, brought, row, &[BOTTOM]);
            }
            Section::Footer => {
                self.add_lines(grid, carried, row, &[BOTTOM]);
            }
        }
    }
}

/// The room that the lines of a table take, and that above and below its
/// rows where it does not start or end.
fn measure(tree: &BoxTree, table: &TableBox) -> Option<(Widths, [f32; 2])> {
    let mut grid = GridRows::new(tree, table)?;
    let mut widths = Widths {
        table: [0.0; 4],
        cells: vec![[0.0; 4]; grid.borders.cells.len()].into_boxed_slice(),
    };
    let count = table.rows.len();
    let generated = table.totals.as_ref().map(|_| {
        let rows = [grid.row(count), grid.row(count + 1)];
        for row in &rows {
            widths.add_row(&grid, row);
        }
        rows
    });
    // The widest line where the table can go on: between two rows of the
    // body, or around the generated rows.
    let mut open = [0.0_f32; 2];
    if let Some([carried, brought]) = &generated {
        let [carried, brought] = [carried, brought].map(Neighbor::Row);
        open = [
            widths.add_lines(&grid, Neighbor::Open, brought, &[TOP]),
            widths.add_lines(&grid, carried, Neighbor::Open, &[BOTTOM]),
        ];
    }
    let mut above: Option<(GridRow, Section)> = None;
    let [mut has_header, mut has_footer] = [false; 2];
    for (index, row) in table.rows.iter().enumerate() {
        if !grid.is_shown(index) {
            continue;
        }
        let section = row.section;
        has_header |= section == Section::Header;
        has_footer |= section == Section::Footer;
        let row = grid.row(index);
        widths.add_row(&grid, &row);
        let before = above
            .as_ref()
            .map_or(Neighbor::Edge, |(row, _)| Neighbor::Row(row));
        let width = widths.add_lines(&grid, before, Neighbor::Row(&row), &[BOTTOM, TOP]);
        match &generated {
            Some(generated) => widths.add_generated(&grid, generated, &row, section),
            None if above.is_some_and(|(_, above)| above == section) => {
                open = open.map(|open| open.max(width));
            }
            None => {}
        }
        above = Some((row, section));
    }
    if let Some((row, _)) = &above {
        widths.add_lines(&grid, Neighbor::Row(row), Neighbor::Edge, &[BOTTOM, TOP]);
    }
    if has_header && table.repeat_header {
        open[0] = widths.table[TOP];
    }
    if has_footer && table.repeat_footer {
        open[1] = widths.table[BOTTOM];
    }
    Some((widths, open.map(|width| width / 2.0)))
}

/// See [`CollapsedBorders::starts`].
fn span_starts(table: &TableBox) -> Box<[usize]> {
    if !table.has_row_span {
        return Box::default();
    }
    let mut starts: Box<[usize]> = (0..table.rows.len()).collect();
    for place in table.cells.iter().map(|cell| cell.place) {
        let spanned = starts.iter_mut().skip(place.row).take(place.row_span);
        for start in spanned {
            *start = place.row.min(*start);
        }
    }
    starts
}

/// Boxes without their own borders. Those of a data table share their
/// styles, and go on doing so.
#[derive(Default)]
struct Plain {
    /// By style, the widths of the lines and whether it is that of a cell:
    /// a row with the classes of its cells shares their style.
    styles: HashMap<(*const BoxStyle, [u32; 4], bool), Rc<BoxStyle>>,
    decorations: HashMap<*const Decoration, Option<Rc<Decoration>>>,
}

impl Plain {
    /// Replaces the borders of a box with room for half of the lines
    /// `widths` around it. Only cells keep their padding.
    fn apply(&mut self, node: &mut BoxNode, widths: [f32; 4], is_cell: bool) {
        let half = |side: usize| Dimension::Length {
            points: widths[side] / 2.0,
            fraction: 0.0,
        };
        let key = (Rc::as_ptr(&node.style), widths.map(f32::to_bits), is_cell);
        let style = self.styles.entry(key).or_insert_with(|| {
            let mut style = (*node.style).clone();
            style.border = Rect {
                left: half(LEFT),
                right: half(RIGHT),
                top: half(TOP),
                bottom: half(BOTTOM),
            };
            if !is_cell {
                style.padding = Rect::all(Dimension::ZERO);
                style.gap = Size {
                    width: Dimension::ZERO,
                    height: Dimension::ZERO,
                };
            }
            Rc::new(style)
        });
        node.style = Rc::clone(style);
        if let Some(decoration) = &node.decoration {
            let plain = self.decorations.entry(Rc::as_ptr(decoration));
            let plain = plain.or_insert_with(|| {
                let mut plain = (**decoration).clone();
                plain.borders = [None; 4];
                plain.is_needed().then(|| Rc::new(plain))
            });
            node.decoration.clone_from(plain);
        }
    }
}

impl BoxTree {
    /// Collapses the borders of the table box `id` if it has the class
    /// `border-collapse`.
    pub(in crate::layout) fn collapse_borders(&mut self, id: BoxId) {
        if !self.node(id).style.collapses_borders {
            return;
        }
        let kind = std::mem::replace(&mut self.node_mut(id).kind, BoxKind::Container);
        let BoxKind::Table(mut table) = kind else {
            self.node_mut(id).kind = kind;
            return;
        };
        let totals = table.totals.as_deref();
        let generated = || {
            totals
                .into_iter()
                .flat_map(|totals| [&totals.carried, &totals.brought])
        };
        let rows: Vec<BoxId> = table
            .rows
            .iter()
            .map(|row| row.id)
            .chain(generated().map(|row| row.id))
            .collect();
        let cells: Vec<BoxId> = table
            .cells
            .iter()
            .map(|cell| cell.id)
            .chain(generated().flat_map(|row| row.cells.iter().map(|cell| cell.id)))
            .collect();
        let specified =
            |ids: &[BoxId]| ids.iter().map(|&id| Specified::of(self.node(id))).collect();
        table.borders = Some(Box::new(CollapsedBorders {
            table: Specified::of(self.node(id)),
            rows: specified(&rows),
            cells: specified(&cells),
            starts: span_starts(&table),
            edges: Box::default(),
            seams: [0.0; 2],
        }));
        let measured = measure(self, &table);
        let mut plain = Plain::default();
        if let Some((widths, seams)) = measured {
            if let Some(borders) = &mut table.borders {
                borders.seams = seams;
            }
            plain.apply(self.node_mut(id), widths.table, false);
            for (&cell, &widths) in cells.iter().zip(&widths.cells) {
                plain.apply(self.node_mut(cell), widths, true);
            }
        }
        for &row in &rows {
            plain.apply(self.node_mut(row), [0.0; 4], false);
        }
        self.node_mut(id).kind = BoxKind::Table(table);
    }
}
