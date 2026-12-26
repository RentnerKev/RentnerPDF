//! Filling the columns of a box, each like a small page.
//!
//! - Content fills the columns of a page from the first to the last and goes
//!   on in the first column of the next page.
//! - Where the content ends, or a forced break ends the page, the columns are
//!   balanced: they are as short as they can be without breaking a rule that
//!   taller columns would keep.
//! - The space below the box (its bottom edges and those around it) is needed
//!   only on the page where the content ends.

use super::{Checkpoint, Cont, ForcedBreaks, Fragment, PageTop, Paginator, Step, WrapReason};
use crate::layout::columns::UsedColumns;
use crate::layout::flow::EPSILON;
use crate::layout::tree::{BoxId, BoxTree, Break};

/// Balanced columns are at most this many points taller than necessary.
const TOLERANCE: f32 = 0.1;
/// How many points taller the second attempt to balance columns is.
const FIRST_STEP: f32 = 4.0;

/// The content of a box with columns.
#[derive(Clone, Copy)]
pub(super) struct Content<'a> {
    pub(super) children: &'a [BoxId],
    pub(super) columns: UsedColumns,
    /// The left edge of the box and the space above its content.
    pub(super) x: f32,
    pub(super) head: f32,
}

/// Columns filled with content.
struct Filled {
    step: Step,
    /// The height of the tallest one, and of all together.
    height: f32,
    total: f32,
    /// The height of the last one with content.
    last: f32,
    /// How many rules had to be broken.
    broken_rules: usize,
}

impl Filled {
    /// Where the content goes on, if it does.
    fn rest(&self) -> Option<&Cont> {
        match &self.step {
            Step::Split(rest) => Some(rest),
            Step::Done | Step::Wrap => None,
        }
    }
}

/// Where columns start, to fill them again.
struct Start {
    checkpoint: Checkpoint,
    diagnostics: usize,
    cont: Option<Cont>,
}

impl Paginator<'_> {
    /// Places `content` or its continuation in the columns of this page.
    /// `tail` is the space below the last child, as in [`Self::place`].
    pub(super) fn place_columns(
        &mut self,
        content: Content<'_>,
        cont: Option<Cont>,
        tail: f32,
    ) -> Step {
        let start = Start {
            checkpoint: self.checkpoint(),
            diagnostics: self.diagnostics.len(),
            cont,
        };
        let full = self.bottom - self.y;
        let mut limit = full - tail;
        if limit <= EPSILON && !self.can_move() {
            // No page has room for the space below.
            limit = full;
        }
        let is_truncated = self.page_top != PageTop::Forced && self.at_page_top();
        if start.cont.is_none() && !is_truncated && content.columns.height <= limit + EPSILON {
            // Balanced as without pages, unless a page break is inside.
            let filled = self.fill_columns(content, &start, content.columns.height, false);
            if matches!(filled.step, Step::Done) {
                return self.end_columns(filled);
            }
        }
        let filled = self.fill_columns(content, &start, limit, false);
        let is_page_end = self.forced_break.is_some_and(|rule| rule != Break::Column);
        match filled.step {
            Step::Wrap => return Step::Wrap,
            Step::Split(_) if !is_page_end => {
                if limit >= full {
                    return self.end_columns(filled);
                }
                let taller = self.fill_columns(content, &start, full, false);
                if matches!(taller.step, Step::Split(_)) {
                    return self.end_columns(taller);
                }
                // All of it would fit, but not the space below: some goes on.
                let filled = self.fill_columns(content, &start, limit, false);
                return self.end_columns(filled);
            }
            Step::Split(_) | Step::Done => {}
        }
        let height = self.balance(content, &start, &filled, limit);
        let filled = self.fill_columns(content, &start, height, false);
        self.end_columns(filled)
    }

    fn end_columns(&mut self, filled: Filled) -> Step {
        self.y += filled.height;
        filled.step
    }

    /// The least height at which the columns hold as much as `filled`, which
    /// is `high` points tall, without breaking more rules.
    fn balance(
        &mut self,
        content: Content<'_>,
        start: &Start,
        filled: &Filled,
        mut high: f32,
    ) -> f32 {
        let mut low = filled.total / f32::from(content.columns.count);
        let mut height = low;
        let mut step = FIRST_STEP;
        while height < high {
            let attempt = self.fill_columns(content, start, height, false);
            let holds_all = !matches!(attempt.step, Step::Wrap)
                && attempt.rest() == filled.rest()
                && attempt.broken_rules <= filled.broken_rules;
            if holds_all {
                high = height;
                if attempt.height < high {
                    // Without the free space below the tallest column.
                    height = attempt.height;
                    continue;
                }
            } else {
                low = height;
            }
            if high - low <= TOLERANCE {
                break;
            }
            // Most columns are only a little taller than the least height.
            height = (low + step).min(low + (high - low) / 2.0);
            step *= 2.0;
        }
        high
    }

    /// Fills columns `height` tall at the position of `start`, which stays
    /// the current one. `is_open_ended` lets the last column take all that is
    /// left.
    fn fill_columns(
        &mut self,
        content: Content<'_>,
        start: &Start,
        height: f32,
        is_open_ended: bool,
    ) -> Filled {
        self.retreat(start.checkpoint);
        self.diagnostics.truncate(start.diagnostics);
        self.forced_break = None;
        let columns = content.columns;
        let page = (self.top, self.bottom);
        let outer = (self.placed_before, self.has_taller_columns, self.page_top);
        let forced_breaks = self.forced_breaks;
        let broken_before = self.broken_rules;
        let y = self.y;
        let is_page_top = self.at_page_top();
        if !is_page_top {
            self.page_top = PageTop::Forced;
        }
        self.top = y;
        self.bottom = y + height;
        let mut filled = Filled {
            step: Step::Wrap,
            height: 0.0,
            total: 0.0,
            last: 0.0,
            broken_rules: 0,
        };
        let mut next = start.cont.clone();
        for index in 0..columns.count {
            let is_last = index + 1 == columns.count;
            if is_last && forced_breaks != ForcedBreaks::All {
                // Without pages, there is nowhere to go on.
                self.forced_breaks = ForcedBreaks::None;
            }
            if is_last && is_open_ended {
                self.bottom = f32::INFINITY;
            }
            let checkpoint = self.checkpoint();
            let diagnostics = self.diagnostics.len();
            self.placed_before = self.placed;
            self.has_taller_columns = outer.1 || (!is_page_top && self.placed > 0);
            let resume = next.clone();
            let x = content.x + columns.offset(index);
            let step = self.place_flow(x, content.head, content.children, next.take(), 0.0);
            let used = self.y - y;
            let is_empty = self.placed == self.placed_before && self.forced_break.is_none();
            match step {
                Step::Done => filled.step = Step::Done,
                Step::Split(rest) if !is_empty => {
                    next = Some(rest.clone());
                    filled.step = Step::Split(rest);
                }
                Step::Split(_) | Step::Wrap => {
                    // Only the next page has room for what comes now.
                    self.retreat(checkpoint);
                    self.y = y;
                    filled.step = resume.map_or(Step::Wrap, Step::Split);
                    break;
                }
            }
            self.y = y;
            filled.height = filled.height.max(used);
            filled.total += used;
            filled.last = used;
            let ends_page = self.forced_break.is_some_and(|rule| rule != Break::Column);
            if is_last || ends_page || matches!(filled.step, Step::Done) {
                break;
            }
            self.page_top = PageTop::after(self.forced_break.take());
            self.forget_moves(diagnostics);
        }
        filled.broken_rules = self.broken_rules - broken_before;
        (self.top, self.bottom) = page;
        (self.placed_before, self.has_taller_columns, self.page_top) = outer;
        self.forced_breaks = forced_breaks;
        filled
    }

    /// Drops the diagnostics from index `from` on that only say why content
    /// goes on in the next column: it stays on its page.
    fn forget_moves(&mut self, from: usize) {
        let mut index = 0;
        self.diagnostics.retain(|diagnostic| {
            index += 1;
            index <= from
                || matches!(
                    diagnostic.reason,
                    WrapReason::ForcedOversize | WrapReason::KeepTogetherTooTall
                )
        });
    }
}

impl BoxTree {
    /// How tall the balanced columns of box `id` are where no page ends in
    /// them, and how far the content reaches in the last one. Its children
    /// are laid out one below the other, `total` points tall together, below
    /// `head`.
    pub(in crate::layout) fn balanced_height(
        &self,
        id: BoxId,
        columns: UsedColumns,
        head: f32,
        total: f32,
    ) -> (f32, f32) {
        let children = self.flow_children(id);
        let content = Content {
            children: &children,
            columns,
            x: 0.0,
            head,
        };
        let mut paginator = Paginator::new(self, ForcedBreaks::Columns);
        let start = Start {
            checkpoint: paginator.checkpoint(),
            diagnostics: 0,
            cont: None,
        };
        let least = total / f32::from(columns.count);
        let tallest_page = self
            .templates
            .iter()
            .map(|template| template.height)
            .fold(0.0, f32::max);
        if least > tallest_page {
            // Pages end in such columns, and balance only the rest.
            let filled = paginator.fill_columns(content, &start, least, true);
            return (filled.height, filled.last);
        }
        let filled = paginator.fill_columns(content, &start, total, false);
        let height = paginator.balance(content, &start, &filled, total);
        let filled = paginator.fill_columns(content, &start, height, true);
        (height, filled.last)
    }

    /// The content of box `id` in its columns where the box is painted whole
    /// on page `page` with its top left corner at `x`, `y`; `None` for a box
    /// without columns.
    pub(in crate::layout) fn whole_columns(
        &self,
        id: BoxId,
        page: usize,
        x: f32,
        y: f32,
    ) -> Option<Vec<Fragment>> {
        let node = self.node(id);
        let columns = *node.columns()?;
        let children = self.flow_children(id);
        let head = node.layout.border.top + node.layout.padding.top;
        let content = Content {
            children: &children,
            columns,
            x,
            head,
        };
        let mut paginator = Paginator::new(self, ForcedBreaks::Columns);
        paginator.page = page;
        paginator.y = y + node.content_offset + head;
        paginator.top = paginator.y;
        let start = Start {
            checkpoint: paginator.checkpoint(),
            diagnostics: 0,
            cont: None,
        };
        paginator.fill_columns(content, &start, columns.height, true);
        Some(paginator.fragments)
    }
}
