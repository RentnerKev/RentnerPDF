//! Fragmentation-aware pagination with the region protocol from D-03.
//!
//! Every formatting context answers "place as much of yourself as fits into
//! the remaining space" with `Done`, `Split(continuation)` or `Wrap` (nothing
//! fits, move on). On an empty page every context must make progress, forcing
//! oversized content if necessary, so pagination always terminates.

use crate::document::{Content, Document, FlexChild, FlexContent, ItemId, Table, TextStyle};
use crate::flex::{self, RowItem, RowItemKind};
use crate::text;

pub const BLOCK_GAP: f32 = 6.0;
pub const ORPHANS: usize = 2;
pub const WIDOWS: usize = 2;
const EPSILON: f32 = 0.01;

#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub kind: PlacedKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlacedKind {
    Lines {
        item: ItemId,
        first_line: usize,
        lines: Vec<String>,
        style: TextStyle,
        forced: bool,
    },
    Image {
        item: ItemId,
        forced: bool,
    },
    TableHeader {
        table: ItemId,
        cells: Vec<String>,
    },
    TableRow {
        table: ItemId,
        row: ItemId,
        cells: Vec<String>,
        forced: bool,
    },
    BroughtForward {
        table: ItemId,
        cents: i64,
    },
    CarriedForward {
        table: ItemId,
        cents: i64,
    },
    PageHeader {
        text: String,
    },
    PageFooter {
        text: String,
    },
}

impl PlacedKind {
    pub fn is_body(&self) -> bool {
        !matches!(self, Self::PageHeader { .. } | Self::PageFooter { .. })
    }

    pub fn is_forced(&self) -> bool {
        matches!(
            self,
            Self::Lines { forced: true, .. }
                | Self::Image { forced: true, .. }
                | Self::TableRow { forced: true, .. }
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub number: usize,
    pub fragments: Vec<Placed>,
}

/// Why content moved to the next page or was forced ("wrap diagnostics").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    KeepWithNext,
    KeepTogether,
    KeepTogetherTooTall,
    WidowsOrphans,
    DoesNotFit,
    ForcedOversize,
    PageBreak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Diagnostic {
    pub page: usize,
    pub item: ItemId,
    pub reason: Reason,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub pages: Vec<Page>,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaginateError {
    NoProgress { page: usize },
}

#[derive(Debug, Clone, PartialEq)]
enum State {
    Start,
    Lines { next: usize },
    Flow { index: usize, child: Box<State> },
    Table { next_row: usize, carried: i64 },
}

enum Step {
    Done,
    Split(State),
    Wrap,
}

struct Cursor {
    page: usize,
    x: f32,
    width: f32,
    top: f32,
    bottom: f32,
    y: f32,
    fragments: Vec<Placed>,
    diagnostics: Vec<Diagnostic>,
}

struct Checkpoint {
    fragments: usize,
    diagnostics: usize,
    y: f32,
}

impl Cursor {
    fn available(&self) -> f32 {
        self.bottom - self.y
    }

    fn is_empty(&self) -> bool {
        self.fragments.is_empty()
    }

    fn page_height(&self) -> f32 {
        self.bottom - self.top
    }

    fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            fragments: self.fragments.len(),
            diagnostics: self.diagnostics.len(),
            y: self.y,
        }
    }

    /// Undoes placement after a probe; probe diagnostics are discarded.
    fn rollback(&mut self, checkpoint: Checkpoint) {
        self.fragments.truncate(checkpoint.fragments);
        self.diagnostics.truncate(checkpoint.diagnostics);
        self.y = checkpoint.y;
    }

    /// Undoes placement when content moves to the next page; the diagnostics
    /// explaining the move are kept.
    fn retreat(&mut self, checkpoint: &Checkpoint) {
        self.fragments.truncate(checkpoint.fragments);
        self.y = checkpoint.y;
    }

    fn push(&mut self, height: f32, kind: PlacedKind) {
        self.fragments.push(Placed {
            x: self.x,
            y: self.y,
            width: self.width,
            height,
            kind,
        });
        self.y += height;
    }

    fn gap(&mut self) {
        if !self.is_empty() {
            self.y += BLOCK_GAP;
        }
    }

    fn note(&mut self, item: ItemId, reason: Reason) {
        self.diagnostics.push(Diagnostic {
            page: self.page,
            item,
            reason,
        });
    }

    fn lines_that_fit(&self, line_height: f32) -> usize {
        ((self.available() + EPSILON) / line_height)
            .floor()
            .max(0.0) as usize
    }
}

/// Paginates a document into pages of positioned fragments.
pub fn paginate(document: &Document) -> Result<Layout, PaginateError> {
    let spec = document.page;
    let mut pages = Vec::new();
    let mut diagnostics = Vec::new();
    let mut state = State::Start;
    loop {
        let page = pages.len() + 1;
        let mut cursor = Cursor {
            page,
            x: spec.margin,
            width: spec.content_width(),
            top: spec.content_top(),
            bottom: spec.content_top() + spec.content_height(),
            y: spec.content_top(),
            fragments: Vec::new(),
            diagnostics: Vec::new(),
        };
        let step = place_flow(&document.body, state, &mut cursor);
        let progressed = !cursor.is_empty();
        diagnostics.append(&mut cursor.diagnostics);
        pages.push(Page {
            number: page,
            fragments: cursor.fragments,
        });
        match step {
            // A trailing page break must not leave an empty last page.
            Step::Done if !progressed && pages.len() > 1 => {
                pages.pop();
                break;
            }
            Step::Done => break,
            Step::Split(rest) if progressed => state = rest,
            Step::Split(_) | Step::Wrap => return Err(PaginateError::NoProgress { page }),
        }
    }
    let total = pages.len();
    for page in &mut pages {
        page.fragments.push(Placed {
            x: spec.margin,
            y: spec.margin,
            width: spec.content_width(),
            height: spec.header_height,
            kind: PlacedKind::PageHeader {
                text: document.header_text.clone(),
            },
        });
        page.fragments.push(Placed {
            x: spec.margin,
            y: spec.height - spec.margin - spec.footer_height,
            width: spec.content_width(),
            height: spec.footer_height,
            kind: PlacedKind::PageFooter {
                text: format!("Page {} of {total}", page.number),
            },
        });
    }
    Ok(Layout { pages, diagnostics })
}

fn place(content: &Content, state: State, cursor: &mut Cursor) -> Step {
    match content {
        Content::Paragraph { id, text, style } => {
            place_lines(*id, text, *style, state, cursor, true)
        }
        Content::Heading { id, text, style } => {
            place_lines(*id, text, *style, state, cursor, false)
        }
        Content::Image { id, height } => place_image(*id, *height, cursor),
        Content::Keep { id, children } => place_keep(*id, children, state, cursor),
        Content::Block { children, .. } => place_flow(children, state, cursor),
        Content::FlexRow { id, gap, children } => place_flex_row(*id, *gap, children, cursor),
        Content::Table(table) => place_table(table, state, cursor),
        Content::PageBreak => Step::Done,
    }
}

fn place_flow(children: &[Content], state: State, cursor: &mut Cursor) -> Step {
    let (mut index, mut child_state) = match state {
        State::Flow { index, child } => (index, *child),
        _ => (0, State::Start),
    };
    let mut placed_any = false;
    while let Some(child) = children.get(index) {
        if let Content::PageBreak = child {
            index += 1;
            if !cursor.is_empty() {
                return Step::Split(State::Flow {
                    index,
                    child: Box::new(State::Start),
                });
            }
            continue;
        }
        let checkpoint = cursor.checkpoint();
        let current = std::mem::replace(&mut child_state, State::Start);
        let fresh = current == State::Start;
        let resume = current.clone();
        let was_empty = cursor.is_empty();
        match place(child, current, cursor) {
            Step::Done => {
                cursor.gap();
                if let (Content::Heading { id, .. }, true, false, Some(next)) =
                    (child, fresh, was_empty, children.get(index + 1))
                {
                    // Keep with next: the following item must at least start on this page.
                    let probe = cursor.checkpoint();
                    let next_fits = !matches!(place(next, State::Start, cursor), Step::Wrap);
                    cursor.rollback(probe);
                    if !next_fits {
                        cursor.rollback(checkpoint);
                        cursor.note(*id, Reason::KeepWithNext);
                        return if placed_any {
                            Step::Split(State::Flow {
                                index,
                                child: Box::new(State::Start),
                            })
                        } else {
                            Step::Wrap
                        };
                    }
                }
                placed_any = true;
                index += 1;
            }
            Step::Split(rest) => {
                return Step::Split(State::Flow {
                    index,
                    child: Box::new(rest),
                });
            }
            Step::Wrap => {
                cursor.retreat(&checkpoint);
                // A continued child keeps its state; a fresh one starts over on the next page.
                return if placed_any || !fresh {
                    Step::Split(State::Flow {
                        index,
                        child: Box::new(resume),
                    })
                } else {
                    Step::Wrap
                };
            }
        }
    }
    Step::Done
}

fn place_lines(
    id: ItemId,
    content: &str,
    style: TextStyle,
    state: State,
    cursor: &mut Cursor,
    splittable: bool,
) -> Step {
    let lines = text::wrap(content, style.font_size, cursor.width);
    let start = match state {
        State::Lines { next } => next,
        _ => 0,
    };
    let remaining = lines.len().saturating_sub(start);
    if remaining == 0 {
        return Step::Done;
    }
    let fit = cursor.lines_that_fit(style.line_height);
    let empty = cursor.is_empty();
    let take = if fit >= remaining {
        remaining
    } else if !splittable {
        if !empty {
            cursor.note(id, Reason::DoesNotFit);
            return Step::Wrap;
        }
        remaining
    } else {
        let respecting = fit.min(remaining.saturating_sub(WIDOWS));
        if respecting >= ORPHANS {
            if respecting < fit {
                cursor.note(id, Reason::WidowsOrphans);
            }
            respecting
        } else if empty {
            fit.max(1)
        } else {
            cursor.note(id, Reason::WidowsOrphans);
            return Step::Wrap;
        }
    };
    let forced = take > fit;
    if forced {
        cursor.note(id, Reason::ForcedOversize);
    }
    let height = take as f32 * style.line_height;
    cursor.push(
        if forced {
            height.min(cursor.available().max(0.0))
        } else {
            height
        },
        PlacedKind::Lines {
            item: id,
            first_line: start,
            lines: lines[start..start + take].to_vec(),
            style,
            forced,
        },
    );
    if start + take < lines.len() {
        Step::Split(State::Lines { next: start + take })
    } else {
        Step::Done
    }
}

fn place_image(id: ItemId, height: f32, cursor: &mut Cursor) -> Step {
    if height <= cursor.available() + EPSILON {
        cursor.push(
            height,
            PlacedKind::Image {
                item: id,
                forced: false,
            },
        );
        Step::Done
    } else if cursor.is_empty() {
        cursor.note(id, Reason::ForcedOversize);
        let clipped = cursor.available();
        cursor.push(
            clipped,
            PlacedKind::Image {
                item: id,
                forced: true,
            },
        );
        Step::Done
    } else {
        cursor.note(id, Reason::DoesNotFit);
        Step::Wrap
    }
}

fn measure_flow(children: &[Content], width: f32) -> f32 {
    let mut scratch = Cursor {
        page: 0,
        x: 0.0,
        width,
        top: 0.0,
        bottom: f32::INFINITY,
        y: 0.0,
        fragments: Vec::new(),
        diagnostics: Vec::new(),
    };
    let _ = place_flow(children, State::Start, &mut scratch);
    scratch
        .fragments
        .iter()
        .map(|f| f.y + f.height)
        .fold(0.0, f32::max)
}

fn place_keep(id: ItemId, children: &[Content], state: State, cursor: &mut Cursor) -> Step {
    if state != State::Start {
        return place_flow(children, state, cursor);
    }
    let height = measure_flow(children, cursor.width);
    if height <= cursor.available() + EPSILON {
        return place_flow(children, State::Start, cursor);
    }
    if height <= cursor.page_height() + EPSILON && !cursor.is_empty() {
        cursor.note(id, Reason::KeepTogether);
        return Step::Wrap;
    }
    // Taller than a whole page: keeping it together is impossible, flow it here.
    cursor.note(id, Reason::KeepTogetherTooTall);
    place_flow(children, State::Start, cursor)
}

fn place_flex_row(id: ItemId, gap: f32, children: &[FlexChild], cursor: &mut Cursor) -> Step {
    let items: Vec<RowItem<'_>> = children
        .iter()
        .map(|child| RowItem {
            grow: child.grow,
            basis: child.basis,
            kind: match &child.content {
                FlexContent::Text { text, style, .. } => RowItemKind::Text {
                    text,
                    font_size: style.font_size,
                    line_height: style.line_height,
                },
                FlexContent::Image { height, .. } => RowItemKind::Fixed { height: *height },
            },
        })
        .collect();
    let row = flex::layout_row(&items, cursor.width, gap);
    let forced = if row.height <= cursor.available() + EPSILON {
        false
    } else if cursor.is_empty() {
        cursor.note(id, Reason::ForcedOversize);
        true
    } else {
        cursor.note(id, Reason::DoesNotFit);
        return Step::Wrap;
    };
    let y = cursor.y;
    for (child, item) in children.iter().zip(&row.items) {
        let (height, kind) = match &child.content {
            FlexContent::Text { id, text, style } => {
                let lines = text::wrap(text, style.font_size, item.width);
                (
                    lines.len() as f32 * style.line_height,
                    PlacedKind::Lines {
                        item: *id,
                        first_line: 0,
                        lines,
                        style: *style,
                        forced,
                    },
                )
            }
            FlexContent::Image { id, height } => (*height, PlacedKind::Image { item: *id, forced }),
        };
        cursor.fragments.push(Placed {
            x: cursor.x + item.x,
            y,
            width: item.width,
            height: if forced {
                height.min(cursor.bottom - y)
            } else {
                height
            },
            kind,
        });
    }
    cursor.y = if forced {
        cursor.bottom
    } else {
        y + row.height
    };
    Step::Done
}

fn column_widths(table: &Table, width: f32) -> Vec<f32> {
    let total: f32 = table.columns.iter().sum::<f32>().max(f32::EPSILON);
    table.columns.iter().map(|fr| width * fr / total).collect()
}

fn row_height(cells: &[String], widths: &[f32], table: &Table) -> f32 {
    let lines = cells
        .iter()
        .zip(widths)
        .map(|(cell, width)| {
            text::wrap(cell, table.style.font_size, width - 2.0 * table.padding).len()
        })
        .max()
        .unwrap_or(0)
        .max(1);
    lines as f32 * table.style.line_height + 2.0 * table.padding
}

fn place_table(table: &Table, state: State, cursor: &mut Cursor) -> Step {
    let (mut next, mut carried) = match state {
        State::Table { next_row, carried } => (next_row, carried),
        _ => (0, 0),
    };
    let widths = column_widths(table, cursor.width);
    let header_height = row_height(&table.header, &widths, table);
    let total_row_height = table.style.line_height + 2.0 * table.padding;
    let reserve = |index: usize| {
        if table.running_totals && index + 1 < table.rows.len() {
            total_row_height
        } else {
            0.0
        }
    };
    let brought_forward = table.running_totals && next > 0;
    let empty = cursor.is_empty();
    let first_need = header_height
        + if brought_forward {
            total_row_height
        } else {
            0.0
        }
        + table.rows.get(next).map_or(0.0, |row| {
            row_height(&row.cells, &widths, table) + reserve(next)
        });
    if first_need > cursor.available() + EPSILON && !empty {
        cursor.note(table.id, Reason::DoesNotFit);
        return Step::Wrap;
    }
    cursor.push(
        header_height,
        PlacedKind::TableHeader {
            table: table.id,
            cells: table.header.clone(),
        },
    );
    if brought_forward {
        cursor.push(
            total_row_height,
            PlacedKind::BroughtForward {
                table: table.id,
                cents: carried,
            },
        );
    }
    let mut placed_rows = 0usize;
    while let Some(row) = table.rows.get(next) {
        let height = row_height(&row.cells, &widths, table);
        let forced = height + reserve(next) > cursor.available() + EPSILON;
        if forced && (placed_rows > 0 || !empty) {
            break;
        }
        if forced {
            cursor.note(row.id, Reason::ForcedOversize);
        }
        let placed_height = if forced {
            (cursor.available() - reserve(next)).max(0.0).min(height)
        } else {
            height
        };
        cursor.push(
            placed_height,
            PlacedKind::TableRow {
                table: table.id,
                row: row.id,
                cells: row.cells.clone(),
                forced,
            },
        );
        carried += row.amount_cents;
        next += 1;
        placed_rows += 1;
    }
    if next < table.rows.len() {
        if table.running_totals {
            cursor.push(
                total_row_height,
                PlacedKind::CarriedForward {
                    table: table.id,
                    cents: carried,
                },
            );
        }
        Step::Split(State::Table {
            next_row: next,
            carried,
        })
    } else {
        Step::Done
    }
}
