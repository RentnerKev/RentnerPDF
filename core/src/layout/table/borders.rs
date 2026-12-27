//! Collapsed borders (`border-collapse`, CSS 2 §17.6.2): the cells next to
//! each other, their rows and the table share one line, in the middle of
//! where the cells meet.
//!
//! - The strongest border wins: `hidden` leaves no line at all, then the
//!   wider one, `double` over `solid` over `dashed` over `dotted`, and that
//!   of a cell over that of a row over that of the table. Of equal ones, the
//!   first cell or row wins.
//! - When the box tree is built, the boxes of the table give up their own
//!   borders and keep room for half of their lines (`room`).
//! - Which line is between two rows depends on the page, as a repeated
//!   header or a running total can come between them: painting finds the
//!   lines for the rows that a page shows ([`GridRows`]).
//! - Where a table goes on, both pages show the whole line between the last
//!   row and the next one. Browsers cut it in halves.

mod room;

use std::cmp::Ordering;
use std::rc::Rc;

use super::TableBox;
use crate::display::Fill;
use crate::layout::box_style::BoxStyle;
use crate::layout::paint::BorderLine;
use crate::layout::paint_style::Decoration;
use crate::layout::tree::{BoxId, BoxNode, BoxTree};
use crate::style::Direction;

const TOP: usize = 0;
const RIGHT: usize = 1;
const BOTTOM: usize = 2;
const LEFT: usize = 3;

/// The borders of a table and its parts as they were specified, and what
/// painting needs to draw the lines.
pub(crate) struct CollapsedBorders {
    table: Specified,
    /// The rows in visual order, then the carried-forward and the
    /// brought-forward row.
    rows: Box<[Specified]>,
    /// The cells of [`TableBox::cells`], then those of the generated rows.
    cells: Box<[Specified]>,
    /// By row, the first one with a cell that spans down to it; empty if no
    /// cell spans rows.
    starts: Box<[usize]>,
    /// The edges of the columns from left to right, relative to the table's
    /// border box; set by the table algorithm.
    pub(super) edges: Box<[f32]>,
    /// The room for half a line above the rows of a page and below them
    /// where the table does not start or end.
    pub(super) seams: [f32; 2],
}

/// The borders of a box before they collapsed.
struct Specified {
    style: Rc<BoxStyle>,
    decoration: Option<Rc<Decoration>>,
}

impl Specified {
    fn of(node: &BoxNode) -> Self {
        Self {
            style: Rc::clone(&node.style),
            decoration: node.decoration.clone(),
        }
    }

    fn border(&self, side: usize, origin: Origin) -> Border {
        if self.style.hides_borders {
            return Border::Hidden;
        }
        let border = &self.style.border;
        let width = [border.top, border.right, border.bottom, border.left][side];
        let width = width.resolve(None).unwrap_or(0.0);
        if width.is_nan() || width <= 0.0 {
            return Border::None;
        }
        let decoration = self.decoration.as_deref();
        Border::Line(Line {
            width,
            style: decoration.map_or(BorderLine::Solid, |decoration| decoration.line),
            fill: decoration.and_then(|decoration| decoration.borders[side]),
            origin,
            place: match (side, self.style.direction) {
                (TOP, _) => Place::Top,
                (BOTTOM, _) => Place::Bottom,
                (LEFT, Direction::Ltr) | (RIGHT, Direction::Rtl) => Place::Start,
                _ => Place::End,
            },
        })
    }
}

/// The box a border belongs to. Of borders that look equally strong, that of
/// the first one wins: the cells in reading order, then the rows, then the
/// table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::layout) enum Origin {
    Cell(usize),
    Row(usize),
    Table,
}

/// The side of its box a border belongs to. Where equal ones meet at a
/// corner, browsers paint them in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::layout) enum Place {
    Start,
    Top,
    End,
    Bottom,
}

enum Border {
    None,
    /// `border-hidden`: no border on this side at all.
    Hidden,
    Line(Line),
}

/// The border that won.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::layout) struct Line {
    pub(in crate::layout) width: f32,
    pub(in crate::layout) style: BorderLine,
    /// `None` for a transparent one, which takes its room.
    pub(in crate::layout) fill: Option<Fill>,
    pub(in crate::layout) origin: Origin,
    place: Place,
}

impl Line {
    /// Compares how strong two lines that meet look, whatever box they
    /// belong to: it decides between their borders first.
    pub(in crate::layout) fn weight(&self, other: &Self) -> Ordering {
        let rank = |line: &Self| match line.style {
            BorderLine::Dotted => 0,
            BorderLine::Dashed => 1,
            BorderLine::Solid => 2,
            BorderLine::Double => 3,
        };
        self.width
            .total_cmp(&other.width)
            .then_with(|| rank(self).cmp(&rank(other)))
    }

    /// Compares the strength of two lines that meet.
    pub(in crate::layout) fn strength(&self, other: &Self) -> Ordering {
        self.weight(other)
            .then_with(|| other.origin.cmp(&self.origin))
            .then_with(|| self.place.cmp(&other.place))
    }
}

/// The line of the strongest of `borders`.
fn conflict(borders: impl IntoIterator<Item = Border>) -> Option<Line> {
    let mut best: Option<Line> = None;
    for border in borders {
        match border {
            Border::None => {}
            Border::Hidden => return None,
            Border::Line(line) => {
                if best.is_none_or(|best| line.strength(&best).is_gt()) {
                    best = Some(line);
                }
            }
        }
    }
    best
}

/// A row of a table with collapsed borders on a page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlacedRow {
    /// Its index in visual order; the carried-forward and brought-forward
    /// rows come after all others.
    pub(crate) row: usize,
    /// Relative to the part of the table on the page.
    pub(crate) top: f32,
    pub(crate) bottom: f32,
    /// Whether the row starts and ends here; one that is split goes on
    /// without a line.
    pub(crate) first: bool,
    pub(crate) last: bool,
}

/// A row of the grid with the cell at each column from left to right.
/// Cells that begin in a row above count, missing and hidden ones do not.
pub(in crate::layout) struct GridRow {
    row: usize,
    cells: Box<[Option<usize>]>,
}

/// What is above or below a line.
#[derive(Clone, Copy)]
pub(in crate::layout) enum Neighbor<'r> {
    Row(&'r GridRow),
    /// Nothing: the line is at the edge of the table.
    Edge,
    /// Nothing on this page, though the table goes on.
    Open,
}

/// Finds the cells of rows and the lines around them.
pub(in crate::layout) struct GridRows<'t> {
    tree: &'t BoxTree,
    table: &'t TableBox,
    borders: &'t CollapsedBorders,
    rtl: bool,
    /// The next row of the table to look at, and the cells of the rows
    /// before it that can reach it, each with the first row below it.
    next: usize,
    open: Vec<Option<(usize, usize)>>,
}

impl<'t> GridRows<'t> {
    /// `None` for a table with separate borders or without columns.
    pub(in crate::layout) fn new(tree: &'t BoxTree, table: &'t TableBox) -> Option<Self> {
        let borders = table.borders.as_deref()?;
        if table.columns.is_empty() {
            return None;
        }
        Some(Self {
            tree,
            table,
            borders,
            rtl: borders.table.style.direction == Direction::Rtl,
            next: 0,
            open: vec![None; table.columns.len()],
        })
    }

    pub(in crate::layout) fn columns(&self) -> usize {
        self.open.len()
    }

    fn is_shown(&self, row: usize) -> bool {
        let row = self.table.rows.get(row);
        row.is_some_and(|row| !self.tree.node(row.id).is_hidden())
    }

    /// The columns of a cell, counted from the left.
    fn span(&self, column: usize, span: usize) -> std::ops::Range<usize> {
        let count = self.columns();
        let (start, end) = (column.min(count), (column + span).min(count));
        if self.rtl {
            count - end..count - start
        } else {
            start..end
        }
    }

    /// Row `row` of the table, or a generated one.
    pub(in crate::layout) fn row(&mut self, row: usize) -> GridRow {
        if row >= self.table.rows.len() {
            return self.generated(row);
        }
        // Pages of a long table do not start over at its first row.
        let start = self.borders.starts.get(row).copied().unwrap_or(row);
        if row < self.next || start > self.next {
            self.next = start;
            self.open.fill(None);
        }
        while self.next <= row {
            let index = self.next;
            self.next += 1;
            for open in &mut self.open {
                *open = open.filter(|&(_, end)| end > index);
            }
            if !self.is_shown(index) {
                continue;
            }
            let cells = self.table.rows[index].cells.clone();
            for cell in cells {
                let Some(place) = self.table.cells.get(cell).map(|cell| cell.place) else {
                    continue;
                };
                if self.tree.node(self.table.cells[cell].id).is_hidden() {
                    continue;
                }
                let end = place.row.saturating_add(place.row_span);
                for column in self.span(place.col, place.col_span) {
                    self.open[column] = Some((cell, end));
                }
            }
        }
        let cells = self.open.iter().map(|open| open.map(|(cell, _)| cell));
        GridRow {
            row,
            cells: cells.collect(),
        }
    }

    fn generated(&self, row: usize) -> GridRow {
        let mut cells = vec![None; self.columns()];
        if let Some(totals) = &self.table.totals {
            let mut first = self.table.cells.len();
            let mut shown = &totals.carried;
            if row > self.table.rows.len() {
                first += totals.carried.cells.len();
                shown = &totals.brought;
            }
            for (index, cell) in shown.cells.iter().enumerate() {
                if !self.tree.node(cell.id).is_hidden() {
                    cells[self.span(cell.col, cell.col_span)].fill(Some(first + index));
                }
            }
        }
        GridRow {
            row,
            cells: cells.into_boxed_slice(),
        }
    }

    /// What is above `row` if it is the first one of a page.
    pub(in crate::layout) fn above(&mut self, row: usize) -> Beyond {
        if row >= self.table.rows.len() {
            return Beyond::Unknown;
        }
        let shown = (0..row).rev().find(|&row| self.is_shown(row));
        shown.map_or(Beyond::Edge, |row| Beyond::Row(self.row(row)))
    }

    /// What is below `row` if it is the last one of a page.
    pub(in crate::layout) fn below(&mut self, row: usize) -> Beyond {
        let count = self.table.rows.len();
        if row >= count {
            return Beyond::Unknown;
        }
        let shown = (row + 1..count).find(|&row| self.is_shown(row));
        shown.map_or(Beyond::Edge, |row| Beyond::Row(self.row(row)))
    }

    fn cell(&self, cell: Option<usize>, side: usize) -> Border {
        let specified = |cell: usize| Some((cell, self.borders.cells.get(cell)?));
        cell.and_then(specified)
            .map_or(Border::None, |(index, cell)| {
                cell.border(side, Origin::Cell(index))
            })
    }

    fn whole_row(&self, row: &GridRow, side: usize) -> Border {
        let specified = self.borders.rows.get(row.row);
        specified.map_or(Border::None, |specified| {
            specified.border(side, Origin::Row(row.row))
        })
    }

    /// The line between two rows at `column`.
    pub(in crate::layout) fn horizontal(
        &self,
        above: Neighbor<'_>,
        below: Neighbor<'_>,
        column: usize,
    ) -> Option<Line> {
        let cell = |neighbor: Neighbor<'_>| match neighbor {
            Neighbor::Row(row) => row.cells[column],
            Neighbor::Edge | Neighbor::Open => None,
        };
        let cells = (cell(above), cell(below));
        if cells.0.is_some() && cells.0 == cells.1 {
            return None;
        }
        // The side of the row, or that of the table opposite to it.
        let outer = |neighbor: Neighbor<'_>, side: usize| match neighbor {
            Neighbor::Row(row) => self.whole_row(row, side),
            Neighbor::Edge => self
                .borders
                .table
                .border(TOP + BOTTOM - side, Origin::Table),
            Neighbor::Open => Border::None,
        };
        conflict([
            self.cell(cells.0, BOTTOM),
            self.cell(cells.1, TOP),
            outer(above, BOTTOM),
            outer(below, TOP),
        ])
    }

    /// The line in `row` left of `column`, or right of the last one.
    pub(in crate::layout) fn vertical(&self, row: &GridRow, column: usize) -> Option<Line> {
        let left = column.checked_sub(1).map(|column| row.cells[column]);
        let right = row.cells.get(column).copied();
        if let (Some(Some(left)), Some(Some(right))) = (left, right)
            && left == right
        {
            return None;
        }
        let cells = [
            self.cell(left.flatten(), RIGHT),
            self.cell(right.flatten(), LEFT),
        ];
        let outer = |is_edge: bool, side: usize| {
            if is_edge {
                [
                    self.whole_row(row, side),
                    self.borders.table.border(side, Origin::Table),
                ]
            } else {
                [Border::None, Border::None]
            }
        };
        let edges = outer(left.is_none(), LEFT)
            .into_iter()
            .chain(outer(right.is_none(), RIGHT));
        conflict(cells.into_iter().chain(edges))
    }
}

/// What is next to the first or the last row of a page.
pub(in crate::layout) enum Beyond {
    Row(GridRow),
    Edge,
    /// Generated rows have no fixed place in the table.
    Unknown,
}

impl Beyond {
    pub(in crate::layout) fn neighbor(&self) -> Neighbor<'_> {
        match self {
            Self::Row(row) => Neighbor::Row(row),
            Self::Edge => Neighbor::Edge,
            Self::Unknown => Neighbor::Open,
        }
    }
}

impl TableBox {
    /// The carried-forward and the brought-forward row in [`PlacedRow::row`].
    pub(in crate::layout) fn generated_rows(&self) -> [Option<usize>; 2] {
        let count = self.rows.len();
        let has_totals = self.totals.is_some();
        [count, count + 1].map(|row| has_totals.then_some(row))
    }

    /// The box of a row in [`PlacedRow::row`].
    pub(in crate::layout) fn row_box(&self, row: usize) -> Option<BoxId> {
        let count = self.rows.len();
        match (self.rows.get(row), &self.totals) {
            (Some(row), _) => Some(row.id),
            (None, Some(totals)) if row == count => Some(totals.carried.id),
            (None, Some(totals)) => Some(totals.brought.id),
            (None, None) => None,
        }
    }

    /// The edges of the columns from left to right, relative to the border
    /// box; empty for a table with separate borders.
    pub(in crate::layout) fn column_edges(&self) -> &[f32] {
        self.borders.as_ref().map_or(&[], |borders| &borders.edges)
    }
}

impl BoxTree {
    /// The rows of a `table` with collapsed borders that is not split.
    pub(in crate::layout) fn placed_rows(&self, table: &TableBox) -> Option<Vec<PlacedRow>> {
        table.borders.as_ref()?;
        let rows = table
            .rows
            .iter()
            .enumerate()
            .filter_map(|(row, table_row)| {
                let node = self.node(table_row.id);
                let (location, size) = (node.layout.location, node.layout.size);
                (!node.is_hidden()).then_some(PlacedRow {
                    row,
                    top: location.y,
                    bottom: location.y + size.height,
                    first: true,
                    last: true,
                })
            });
        Some(rows.collect())
    }
}
