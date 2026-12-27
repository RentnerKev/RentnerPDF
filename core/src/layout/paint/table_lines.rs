//! The lines of tables with collapsed borders: one above and below each row
//! in every column, and one on both sides of each cell. The layout of the
//! table knows which border won there.
//!
//! Where lines cross, the strongest one goes through and the others end at
//! it. A line goes on below one that covers it, as rasterizers can show a gap
//! between areas that only touch. So weaker lines are painted first, and
//! equal ones in a row are one area.

use std::cmp::Ordering;

use super::shapes::{Bounds, DOT, THREE_PX, dashes, dots};
use super::{BorderLine, Painter};
use crate::display::{
    ArtifactKind, DisplayItem, Fill, LineCap, Mark, Segment, StrokedPath, VectorPath,
};
use crate::layout::table::{GridRows, Line, Neighbor, PlacedRow};
use crate::layout::tree::BoxId;

/// The lines around the cells of the rows on a page.
struct Lines {
    /// The top edges of the rows and the bottom edge of the last one.
    y: Vec<f32>,
    /// The left edges of the columns and the right edge of the last one.
    x: Vec<f32>,
    /// By row edge and column.
    horizontal: Vec<Vec<Option<Line>>>,
    /// By row and column edge.
    vertical: Vec<Vec<Option<Line>>>,
}

/// Where lines come from to the point where a row and a column edge cross.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Above,
    Left,
    Right,
    Below,
}

/// The crossing of a row edge and a column edge.
struct Crossing {
    sides: [Option<Line>; 4],
    winner: Option<(Side, Line)>,
    /// The widths of the widest vertical and the widest horizontal line.
    width: f32,
    height: f32,
}

/// A straight part of a line, which one or more cells share.
struct Part {
    line: Line,
    /// Whether it ends at a line that is stronger or weaker only for the box
    /// it belongs to.
    is_contested: bool,
    fill: Fill,
    is_vertical: bool,
    /// The middle of the line across its direction, and its ends along it.
    middle: f32,
    start: f32,
    end: f32,
}

impl Lines {
    fn new(grid: &mut GridRows<'_>, rows: &[PlacedRow], x: Vec<f32>, top: f32) -> Self {
        let columns = grid.columns();
        let mut lines = Self {
            y: rows.iter().map(|row| top + row.top).collect(),
            x,
            horizontal: Vec::with_capacity(rows.len() + 1),
            vertical: Vec::with_capacity(rows.len()),
        };
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
            return lines;
        };
        let between = |grid: &GridRows<'_>, above: Neighbor<'_>, below: Neighbor<'_>| {
            let line = |column| grid.horizontal(above, below, column);
            (0..columns).map(line).collect::<Vec<_>>()
        };
        let start = first.first.then(|| grid.above(first.row));
        let mut previous = None;
        for placed in rows {
            let row = grid.row(placed.row);
            let above = match (&previous, &start) {
                (Some((row, true)), _) => Neighbor::Row(row),
                (None, Some(start)) => start.neighbor(),
                (Some((_, false)), _) | (None, None) => Neighbor::Open,
            };
            let below = if placed.first {
                Neighbor::Row(&row)
            } else {
                Neighbor::Open
            };
            lines.horizontal.push(between(grid, above, below));
            let line = |column| grid.vertical(&row, column);
            lines.vertical.push((0..=columns).map(line).collect());
            previous = Some((row, placed.last));
        }
        if let Some((row, true)) = &previous {
            let end = grid.below(last.row);
            lines
                .horizontal
                .push(between(grid, Neighbor::Row(row), end.neighbor()));
        } else {
            lines.horizontal.push(vec![None; columns]);
        }
        lines.y.push(top + last.bottom);
        lines
    }

    fn crossing(&self, row: usize, column: usize) -> Crossing {
        let vertical = |row: Option<usize>| *self.vertical.get(row?)?.get(column)?;
        let horizontal = |column: Option<usize>| *self.horizontal.get(row)?.get(column?)?;
        let sides = [
            (Side::Above, vertical(row.checked_sub(1))),
            (Side::Left, horizontal(column.checked_sub(1))),
            (Side::Right, horizontal(Some(column))),
            (Side::Below, vertical(Some(row))),
        ];
        let width = |side: usize| sides[side].1.map_or(0.0, |line| line.width);
        let lines = sides.iter().filter_map(|&(side, line)| Some((side, line?)));
        let winner = lines.max_by(|a, b| a.1.strength(&b.1));
        Crossing {
            sides: sides.map(|(_, line)| line),
            winner,
            width: width(0).max(width(3)),
            height: width(1).max(width(2)),
        }
    }

    /// The straight parts of all lines, in the order they are painted.
    fn parts(&self) -> Vec<Part> {
        let mut parts: Vec<Part> = Vec::new();
        for (row, lines) in self.horizontal.iter().enumerate() {
            let before = parts.len();
            for (column, line) in lines.iter().enumerate() {
                let Some((line, fill)) = visible(*line) else {
                    continue;
                };
                let ends = [column, column + 1].map(|column| self.crossing(row, column));
                let part = Part {
                    line,
                    fill,
                    is_contested: ends.iter().any(|end| end.is_contested(&line)),
                    is_vertical: false,
                    middle: self.y[row],
                    start: self.x[column] - ends[0].reach(Side::Right, &line, ends[0].width),
                    end: self.x[column + 1] + ends[1].reach(Side::Left, &line, ends[1].width),
                };
                part.add_to(&mut parts, before);
            }
        }
        for column in 0..self.x.len() {
            let before = parts.len();
            for (row, lines) in self.vertical.iter().enumerate() {
                let Some((line, fill)) = visible(lines[column]) else {
                    continue;
                };
                let ends = [row, row + 1].map(|row| self.crossing(row, column));
                let part = Part {
                    line,
                    fill,
                    is_contested: ends.iter().any(|end| end.is_contested(&line)),
                    is_vertical: true,
                    middle: self.x[column],
                    start: self.y[row] - ends[0].reach(Side::Below, &line, ends[0].height),
                    end: self.y[row + 1] + ends[1].reach(Side::Above, &line, ends[1].height),
                };
                part.add_to(&mut parts, before);
            }
        }
        parts.sort_by(|a, b| a.line.strength(&b.line));
        parts
    }
}

impl Crossing {
    /// Whether another line here looks as strong as `line` and different.
    fn is_contested(&self, line: &Line) -> bool {
        let is_rival =
            |other: &Line| other.weight(line) == Ordering::Equal && other.fill != line.fill;
        self.sides.iter().flatten().any(is_rival)
    }

    /// How far `line`, which comes from `side`, reaches past the middle of
    /// the crossing, which is `size` long in its direction.
    fn reach(&self, side: Side, line: &Line, size: f32) -> f32 {
        let Some((winner_side, winner)) = &self.winner else {
            return 0.0;
        };
        if *winner_side == side || winner.covers(line) {
            size / 2.0
        } else {
            -size / 2.0
        }
    }
}

/// A line that is painted, with its color.
fn visible(line: Option<Line>) -> Option<(Line, Fill)> {
    let line = line?;
    Some((line, line.fill?))
}

impl Line {
    fn is_double(&self) -> bool {
        self.style == BorderLine::Double && self.width >= THREE_PX
    }

    fn is_broken(&self) -> bool {
        matches!(self.style, BorderLine::Dashed | BorderLine::Dotted)
    }

    /// Whether `other` can go on below this line where the two cross. Equal
    /// lines of the same box go through each other, as in browsers.
    fn covers(&self, other: &Self) -> bool {
        let is_alike = self.origin == other.origin && self.weight(other).is_eq();
        let is_solid = !self.is_broken() && !self.is_double();
        let is_opaque = self.fill.is_some_and(|fill| fill.opacity >= 1.0);
        is_opaque && (is_alike || is_solid && !other.is_broken())
    }
}

impl Part {
    /// Appends the part to `parts`, or to an equal one from index `from` on
    /// that ends where it starts.
    fn add_to(self, parts: &mut Vec<Self>, from: usize) {
        if let Some(last) = parts[from..].last_mut()
            && last.line.weight(&self.line) == Ordering::Equal
            && last.fill == self.fill
            && (last.line.origin == self.line.origin || !(last.is_contested || self.is_contested))
            && !self.line.is_broken()
            && self.start <= last.end + 0.001
        {
            last.end = self.end;
            last.is_contested |= self.is_contested;
        } else if self.end > self.start {
            parts.push(self);
        }
    }

    /// The area `width` wide that begins `from` the upper or left edge of the
    /// line.
    fn area(&self, from: f32, width: f32) -> Bounds {
        let across = self.middle - self.line.width / 2.0 + from;
        let length = self.end - self.start;
        if self.is_vertical {
            Bounds {
                x: across,
                y: self.start,
                width,
                height: length,
            }
        } else {
            Bounds {
                x: self.start,
                y: across,
                width: length,
                height: width,
            }
        }
    }

    /// The dashes or dots of the line, from one end to the other.
    fn stroke(&self) -> StrokedPath {
        let width = self.line.width;
        let is_dotted = self.line.style == BorderLine::Dotted;
        let (mut start, mut end) = (self.start, self.end);
        let (cap, dash) = if is_dotted {
            // The middle of the first and the last dot.
            let inset = width.min(end - start) / 2.0;
            (start, end) = (start + inset, end - inset);
            (LineCap::Round, dots(width, end - start))
        } else {
            (LineCap::Butt, dashes(width, end - start))
        };
        // A single dot needs some length to be drawn.
        let end = end.max(start + DOT);
        let segments = if self.is_vertical {
            vec![
                Segment::MoveTo(self.middle, start),
                Segment::LineTo(self.middle, end),
            ]
        } else {
            vec![
                Segment::MoveTo(start, self.middle),
                Segment::LineTo(end, self.middle),
            ]
        };
        StrokedPath {
            path: VectorPath { segments },
            width,
            fill: self.fill,
            cap,
            dash,
        }
    }
}

impl Painter<'_, '_> {
    /// Draws the lines of table `id` between its `rows`; `x` and `y` are the
    /// origin of its part on this page.
    pub(super) fn table_lines(&mut self, id: BoxId, x: f32, y: f32, rows: &[PlacedRow]) {
        let node = self.tree.node(id);
        let Some((table, mut grid)) = node
            .table()
            .filter(|_| node.visible)
            .and_then(|table| Some((table, GridRows::new(self.tree, table)?)))
        else {
            return;
        };
        let edges: Vec<f32> = table.column_edges().iter().map(|edge| x + edge).collect();
        if edges.len() != grid.columns() + 1 {
            return;
        }
        let parts = Lines::new(&mut grid, rows, edges, y).parts();
        if parts.is_empty() {
            return;
        }
        let artifact = self.artifact.unwrap_or(ArtifactKind::Layout);
        self.mark(Mark::Artifact(artifact));
        for part in &parts {
            let width = part.line.width;
            if part.line.is_broken() {
                self.items
                    .push(DisplayItem::Stroke(Box::new(part.stroke())));
                continue;
            }
            let (first, second) = if part.line.is_double() {
                let third = width / 3.0;
                (part.area(0.0, third), Some(part.area(width - third, third)))
            } else {
                (part.area(0.0, width), None)
            };
            for area in std::iter::once(first).chain(second) {
                self.rect(area.x, area.y, area.width, area.height, part.fill);
            }
        }
    }
}
