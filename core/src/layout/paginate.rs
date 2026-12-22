//! Pagination with the region protocol from Spike A (D-03).
//!
//! Every box answers "place as much of yourself as fits on this page" with
//! [`Step::Done`], [`Step::Split`] and a continuation, or [`Step::Wrap`]
//! (nothing fits, move to the next page). Each page template is filled page
//! by page from the previous page's continuation.
//!
//! Rules:
//!
//! - Guaranteed progress: on a page without content every box places
//!   something, forcing oversized content with a `ForcedOversize`
//!   diagnostic, so pagination always terminates.
//! - Fragments of a split box are sliced (`box-decoration-break: slice`):
//!   the top border and padding belong to the first fragment, the bottom
//!   ones to the last; other fragments reach the bottom of the page.
//! - Spacing between siblings (collapsed margins, gaps) that adjoins an
//!   unforced break is truncated; after a forced break it is kept (CSS
//!   Fragmentation 3, §5.2). Space after the last content of a page's flow
//!   (the last child's bottom margin) is truncated as well: it never moves
//!   content to another page.
//! - `break-before-page`/`break-after-page` force breaks except at the top
//!   of a page and after the last box. `left` and `right` add a blank page
//!   when the content would go on with a page of the other side: a page of
//!   the template that ends, with its header, footer and letterhead but
//!   neither its `first` nor its `last` variant. No blank page comes before
//!   the document's first page.
//! - When a box cannot start on a page, the break moves back over
//!   `break-after-avoid` (`keep-with-next`) and `break-before-avoid`
//!   boundaries, so a heading follows its paragraph (unless the heading is
//!   the first content of its page);
//!   `break-inside-avoid` keeps a box on one page if it fits on one (forced
//!   breaks inside it still apply); paragraphs keep at least `orphans` lines
//!   before and `widows` lines after a break.
//! - Tables break between body row blocks (`table`): header rows repeat at
//!   the top and footer rows at the bottom of every page, running totals
//!   add carried-forward and brought-forward rows, and the continuation
//!   carries the next block and the sums so far.
//! - Each page's content area is its template's content box minus the
//!   space reserved for the page's header and footer (`template`). The last
//!   page of a template takes the `last` variant: when its content does not
//!   fit that variant's area, the page ends where that area would end and
//!   the rest continues on a new last page.

use std::ops::Range;

use super::flow::{Band, EPSILON, Mode};
use super::template::{Area, PageLook, Place};
use super::tree::{BoxId, BoxTree, Break, PageTemplate};

mod table;
use crate::cancel::CancelToken;
pub(crate) use crate::diagnostic::WrapReason;
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;
use crate::progress::Progress;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Diagnostic {
    /// Index of the page in the output.
    pub(crate) page: usize,
    pub(crate) node: BoxId,
    pub(crate) reason: WrapReason,
}

/// A positioned piece of a box on one page; coordinates are points from
/// the page's top left corner, `x` and `y` the box's border-box origin.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fragment {
    pub(crate) node: BoxId,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) height: f32,
    pub(crate) kind: FragmentKind,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum FragmentKind {
    /// Background and borders of (part of) a box; `first` and `last` say
    /// whether the fragment carries the box's top and bottom edges.
    Box { first: bool, last: bool },
    /// Lines of a paragraph; `y` is the top of the first of them.
    Lines { lines: Range<usize>, forced: bool },
    /// A box painted whole with its subtree.
    Atomic { forced: bool },
    /// An absolutely positioned box, painted whole with its subtree on the
    /// page where its containing block starts.
    Positioned,
    /// A generated running-total row (`node`) showing `sums`, the running
    /// sum of each column. `texts` indexes the sums' shaped texts, which
    /// layout adds after pagination.
    Totals {
        sums: Box<[i128]>,
        texts: Range<usize>,
    },
}

pub(crate) struct Page {
    pub(crate) template: usize,
    /// The page's header, footer and letterhead.
    pub(crate) look: PageLook,
    /// The page's content area.
    pub(crate) area: Area,
    /// How far the page's content, header and footer moved right: on even
    /// pages of a template with mirrored margins, the swap of its left and
    /// right padding.
    pub(crate) shift: f32,
    pub(crate) fragments: Vec<Fragment>,
}

impl Page {
    /// Whether the page was only added to reach a left or right page: every
    /// other one has a fragment of its page box.
    fn is_blank(&self) -> bool {
        self.fragments.is_empty()
    }
}

pub(crate) struct Pagination {
    pub(crate) pages: Vec<Page>,
    pub(crate) diagnostics: Vec<Diagnostic>,
}

/// Where a box continues on the next page.
#[derive(Debug, Clone, PartialEq)]
enum Cont {
    /// A block flow or flex column: the next child and that child's own
    /// continuation if it was split.
    Children {
        index: usize,
        child: Option<Box<Cont>>,
    },
    /// A paragraph: the next line.
    Lines { next: usize },
    /// A flex row or grid: the next band.
    Bands { next: usize },
    /// A table: the next body row block, the running sum per column and,
    /// when that block is a row split across pages, where each of its
    /// cells continues.
    Table {
        next: usize,
        sums: Box<[i128]>,
        row: Option<Box<[table::CellState]>>,
    },
}

enum Step {
    Done,
    Split(Cont),
    Wrap,
}

/// A child that finished on the current page in this call.
struct Finished {
    index: usize,
    /// State before the child (and the space above it).
    checkpoint: Checkpoint,
    /// Whether the child may move to the next page for a keep rule.
    movable: bool,
}

#[derive(Clone, Copy)]
struct Checkpoint {
    fragments: usize,
    y: f32,
    placed: usize,
}

/// Paginates every page template of `tree`; `reserved` is the height kept
/// for each header and footer.
///
/// # Errors
///
/// [`ErrorCode::LimitExceeded`] beyond `limits.max_pages` pages,
/// [`ErrorCode::InvalidDocument`] when a header and footer leave no room for
/// content and [`ErrorCode::Aborted`] once `cancel` is cancelled (checked
/// for every page). Reports every page to `progress`.
pub(super) fn paginate(
    tree: &BoxTree,
    reserved: &[f32],
    limits: &Limits,
    cancel: &CancelToken,
    progress: &Progress<'_>,
) -> Result<Pagination, Error> {
    let mut paginator = Paginator {
        tree,
        page: 0,
        top: 0.0,
        bottom: 0.0,
        y: 0.0,
        placed: 0,
        unforced_top: false,
        forced_break: None,
        shift: 0.0,
        fragments: Vec::new(),
        diagnostics: Vec::new(),
    };
    let mut pages: Vec<Page> = Vec::new();
    // The break before the next page, which may ask for a blank one.
    let mut break_before = Break::Auto;
    for (index, template) in tree.templates.iter().enumerate() {
        let variants = &template.variants;
        let root = &tree.node(template.root).flow;
        break_before = break_before.join(root.break_before);
        let mut cont = None;
        let mut first = true;
        let mut after_forced_break = false;
        loop {
            cancel.check()?;
            if !pages.is_empty() {
                progress.paginated(pages.len());
            }
            if pages.len() >= limits.max_pages {
                return Err(Error::new(
                    ErrorCode::LimitExceeded,
                    format!("layout needs more than {} pages", limits.max_pages),
                ));
            }
            let number = pages.len();
            if let Some(previous) = pages.last()
                && !break_before.allows_page(number.is_multiple_of(2))
            {
                pages.push(blank_page(tree, previous.template, number, reserved));
                break_before = Break::Auto;
                continue;
            }
            let unforced_top = !first && !after_forced_break;
            let place = Place {
                first,
                last: false,
                odd: number.is_multiple_of(2),
            };
            let mut look = variants.look(place);
            let mut area = tree.area(template, look, reserved)?;
            // The continuation this page starts from, to place it again as
            // the template's last page.
            let start = variants.has_last().then(|| cont.clone());
            let mark = paginator.diagnostics.len();
            let mut step = paginator.fill(number, template, area, unforced_top, cont.take());
            if let (Step::Done, Some(start)) = (&step, start) {
                let last_look = variants.look(Place {
                    last: true,
                    ..place
                });
                let last_area = tree.area(template, last_look, reserved)?;
                if same_area(last_area, area) {
                    (look, area) = (last_look, last_area);
                } else {
                    paginator.undo(mark);
                    step = paginator.fill(number, template, last_area, unforced_top, start.clone());
                    if matches!(step, Step::Done) {
                        (look, area) = (last_look, last_area);
                    } else {
                        // The rest does not fit the last page's area: this
                        // page ends where that area would, the rest goes on.
                        paginator.undo(mark);
                        let limited = Area {
                            top: area.top,
                            bottom: (area.top + last_area.height()).min(area.bottom),
                        };
                        step = paginator.fill(number, template, limited, unforced_top, start);
                    }
                }
            }
            let progressed = paginator.placed > 0;
            let forced_break = paginator.forced_break.take();
            after_forced_break = forced_break.is_some();
            break_before = forced_break.unwrap_or_default();
            let mut fragments = std::mem::take(&mut paginator.fragments);
            let shift = if place.odd {
                0.0
            } else {
                template.mirror_shift
            };
            if shift != 0.0 {
                mirror(tree, template.root, shift, &mut fragments);
            }
            pages.push(Page {
                template: index,
                look,
                area,
                shift,
                fragments,
            });
            match step {
                // Nothing was left for this page: no empty last page.
                Step::Done if !progressed && !first => {
                    pages.pop();
                    pages.pop_if(|page| page.is_blank());
                    let count = pages.len();
                    paginator
                        .diagnostics
                        .retain(|diagnostic| diagnostic.page < count);
                    // The page before is the template's last one now.
                    let previous_first = count
                        .checked_sub(2)
                        .and_then(|before| pages.get(before))
                        .is_none_or(|before| before.template != index);
                    if let Some(previous) = pages.last_mut()
                        && previous.template == index
                    {
                        let last_look = variants.look(Place {
                            first: previous_first,
                            last: true,
                            odd: (count - 1).is_multiple_of(2),
                        });
                        if let Ok(last_area) = tree.area(template, last_look, reserved)
                            && same_area(last_area, previous.area)
                        {
                            previous.look = last_look;
                        }
                    }
                    break;
                }
                Step::Done => break,
                Step::Split(next) if progressed => cont = Some(next),
                Step::Split(_) | Step::Wrap => {
                    return Err(Error::new(
                        ErrorCode::Internal,
                        format!("pagination made no progress on page {}", pages.len()),
                    ));
                }
            }
            first = false;
        }
        break_before = root.break_after;
    }
    progress.paginated(pages.len());
    Ok(Pagination {
        pages,
        diagnostics: paginator.diagnostics,
    })
}

/// A page without content before a left or right page: page `number` (from
/// 0) of the output, as any other page of template `index` looks. Its header
/// and footer need not leave room for content.
fn blank_page(tree: &BoxTree, index: usize, number: usize, reserved: &[f32]) -> Page {
    let template = &tree.templates[index];
    let odd = number.is_multiple_of(2);
    let look = template.variants.look(Place {
        first: false,
        last: false,
        odd,
    });
    Page {
        template: index,
        look,
        area: BoxTree::space_between_regions(template, look, reserved),
        shift: if odd { 0.0 } else { template.mirror_shift },
        fragments: Vec::new(),
    }
}

/// Moves the content of a page with mirrored margins `shift` to the right:
/// every fragment but the page root's own, which spans the page, and boxes
/// positioned against the page by a `left` or `right` inset.
fn mirror(tree: &BoxTree, root: BoxId, shift: f32, fragments: &mut [Fragment]) {
    let auto = crate::layout::box_style::Dimension::Auto;
    let page = tree.node(root);
    for fragment in fragments {
        let fixed = match fragment.kind {
            FragmentKind::Positioned => {
                let inset = &tree.node(fragment.node).style.inset;
                (inset.left != auto || inset.right != auto)
                    && page.hoisted().contains(&fragment.node)
            }
            _ => fragment.node == root,
        };
        if !fixed {
            fragment.x += shift;
        }
    }
}

fn same_area(a: Area, b: Area) -> bool {
    (a.top - b.top).abs() <= EPSILON && (a.bottom - b.bottom).abs() <= EPSILON
}

struct Paginator<'t> {
    tree: &'t BoxTree,
    /// Index of the page being filled.
    page: usize,
    /// The content area of the page.
    top: f32,
    bottom: f32,
    y: f32,
    /// Lines and atomic boxes placed on the page; boxes that only started
    /// do not count, so "nothing placed yet" decides when to force content.
    placed: usize,
    /// The page follows an unforced break: spacing at its top is dropped.
    unforced_top: bool,
    /// The forced break that ends the page, if one does.
    forced_break: Option<Break>,
    /// Vertical offset of enclosing relatively positioned boxes.
    shift: f32,
    fragments: Vec<Fragment>,
    diagnostics: Vec<Diagnostic>,
}

impl Paginator<'_> {
    /// Fills page `page` with `template`'s content from `cont` within `area`.
    fn fill(
        &mut self,
        page: usize,
        template: &PageTemplate,
        area: Area,
        unforced_top: bool,
        cont: Option<Cont>,
    ) -> Step {
        self.page = page;
        self.top = area.top;
        self.bottom = area.bottom;
        self.y = area.top;
        self.placed = 0;
        self.unforced_top = unforced_top;
        self.forced_break = None;
        self.shift = 0.0;
        self.place(template.root, 0.0, cont, 0.0)
    }

    /// Discards the page being filled and the diagnostics after `mark`.
    fn undo(&mut self, mark: usize) {
        self.fragments.clear();
        self.diagnostics.truncate(mark);
        self.placed = 0;
        self.forced_break = None;
    }

    fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            fragments: self.fragments.len(),
            y: self.y,
            placed: self.placed,
        }
    }

    /// Undoes placement when content moves to the next page; the diagnostics
    /// that explain the move stay.
    fn retreat(&mut self, checkpoint: Checkpoint) {
        self.fragments.truncate(checkpoint.fragments);
        self.y = checkpoint.y;
        self.placed = checkpoint.placed;
    }

    /// Ends the page with a forced break. The cells of a split row can each
    /// ask for one.
    fn force_break(&mut self, rule: Break) {
        self.forced_break = Some(self.forced_break.map_or(rule, |other| other.join(rule)));
    }

    fn note(&mut self, node: BoxId, reason: WrapReason) {
        self.diagnostics.push(Diagnostic {
            page: self.page,
            node,
            reason,
        });
    }

    fn fits(&self, height: f32) -> bool {
        self.y + height <= self.bottom + EPSILON
    }

    fn at_page_top(&self) -> bool {
        self.y <= self.top + EPSILON
    }

    /// Adds the space before a box unless it adjoins an unforced break.
    fn space(&mut self, spacing: f32) {
        if !(self.unforced_top && self.at_page_top()) {
            self.y += spacing;
        }
    }

    /// Starts a box fragment at the current position; returns its index.
    fn open_box(&mut self, node: BoxId, x: f32, first: bool) -> usize {
        self.fragments.push(Fragment {
            node,
            x,
            y: self.y + self.shift,
            height: 0.0,
            kind: FragmentKind::Box { first, last: false },
        });
        self.fragments.len() - 1
    }

    /// Ends a box fragment at the current position (`last`) or, when the
    /// box continues, at the bottom of the page.
    fn close_box(&mut self, index: usize, last: bool) {
        let end = if last {
            self.y
        } else {
            self.bottom.max(self.y)
        } + self.shift;
        if let Some(fragment) = self.fragments.get_mut(index) {
            fragment.height = (end - fragment.y).max(0.0);
            if let FragmentKind::Box { last: is_last, .. } = &mut fragment.kind {
                *is_last = last;
            }
        }
    }

    /// Absolutely positioned boxes go with the first fragment of their
    /// containing block.
    fn place_hoisted(&mut self, node: BoxId, x: f32, top: f32) {
        let container = self.tree.node(node);
        if container.hoisted().is_empty() {
            return;
        }
        // A page root starts at the top of the content area and has no
        // vertical padding, while its horizontal padding is the page's: its
        // padding box spans the page width but not the page height. `top`
        // and `bottom` insets are measured from the page edges instead, like
        // `left` and `right`.
        let page_height = self
            .tree
            .templates
            .iter()
            .find(|template| template.root == node)
            .map(|template| template.height);
        for &id in container.hoisted() {
            let child = self.tree.node(id);
            if child.is_hidden() {
                continue;
            }
            let y = match page_height {
                Some(_) if child.style.inset.top != crate::layout::box_style::Dimension::Auto => {
                    child.layout.location.y
                }
                Some(height)
                    if child.style.inset.bottom != crate::layout::box_style::Dimension::Auto =>
                {
                    child.layout.location.y + height - container.layout.size.height
                }
                _ => top + child.layout.location.y,
            };
            self.fragments.push(Fragment {
                node: id,
                x: x + child.layout.location.x,
                y,
                height: child.layout.size.height,
                kind: FragmentKind::Positioned,
            });
        }
    }

    /// Places a box (or its continuation) with its border-box left edge at
    /// `x`. `tail` is the space that must stay free below the box if it
    /// finishes on this page: the bottom edges of the ancestors it is the
    /// last child of.
    fn place(&mut self, id: BoxId, x: f32, cont: Option<Cont>, tail: f32) -> Step {
        let node = self.tree.node(id);
        let flow = &node.flow;
        let (dx, dy) = flow.offset;
        let x = x + dx;
        if cont.is_none() && node.breaks.avoid_inside && flow.mode != Mode::Atomic {
            let needed = flow.height + tail;
            if !self.fits(needed) {
                if needed <= self.bottom - self.top + EPSILON && self.placed > 0 {
                    self.note(id, WrapReason::KeepTogether);
                    return Step::Wrap;
                }
                // Taller than the space an empty page leaves for it: split.
                self.note(id, WrapReason::KeepTogetherTooTall);
            }
        }
        self.shift += dy;
        let step = match &flow.mode {
            Mode::Atomic => self.place_atomic(id, x, tail),
            Mode::Lines => self.place_lines(id, x, cont, tail),
            Mode::Children(children) => self.place_children(id, x, children, cont, tail),
            Mode::Bands(bands) => self.place_bands(id, x, bands, cont, tail),
            Mode::Table(table) => self.place_table(id, x, table, cont, tail),
        };
        self.shift -= dy;
        step
    }

    fn place_atomic(&mut self, id: BoxId, x: f32, tail: f32) -> Step {
        let height = self.tree.node(id).flow.height;
        let fits = self.fits(height + tail);
        if !fits {
            if self.placed > 0 {
                self.note(id, WrapReason::DoesNotFit);
                return Step::Wrap;
            }
            self.note(id, WrapReason::ForcedOversize);
        }
        self.fragments.push(Fragment {
            node: id,
            x,
            y: self.y + self.shift,
            height,
            kind: FragmentKind::Atomic { forced: !fits },
        });
        self.y += height;
        self.placed += 1;
        Step::Done
    }

    fn place_lines(&mut self, id: BoxId, x: f32, cont: Option<Cont>, tail: f32) -> Step {
        let node = self.tree.node(id);
        let Some(leaf) = self.tree.text(id) else {
            return self.place_atomic(id, x, tail);
        };
        let lines = &leaf.lines.lines;
        let (start, fresh) = match cont {
            Some(Cont::Lines { next }) => (next, false),
            _ => (0, true),
        };
        let box_index = self.open_box(id, x, fresh);
        if fresh {
            self.y += node.flow.head;
        }
        let remaining = lines.len().saturating_sub(start);
        let available = self.bottom - self.y;
        let mut fit = 0;
        let mut used = 0.0;
        for line in lines.iter().skip(start) {
            if used + line.height > available + EPSILON {
                break;
            }
            used += line.height;
            fit += 1;
        }
        let own_tail = node.flow.tail;
        let take = if fit == remaining && used + own_tail + tail <= available + EPSILON {
            remaining
        } else {
            let widows = usize::from(node.breaks.widows);
            let orphans = usize::from(node.breaks.orphans);
            let allowed = fit.min(remaining.saturating_sub(widows));
            if allowed >= orphans.max(1) {
                if allowed < fit {
                    self.note(id, WrapReason::WidowsOrphans);
                }
                allowed
            } else if self.placed == 0 {
                // Nothing else is on the page: break the rules rather than
                // make no progress.
                if fit == 0 || fit == remaining {
                    self.note(id, WrapReason::ForcedOversize);
                } else {
                    self.note(id, WrapReason::WidowsOrphans);
                }
                fit.max(1).min(remaining)
            } else {
                let reason = if fit == 0 {
                    WrapReason::DoesNotFit
                } else {
                    WrapReason::WidowsOrphans
                };
                self.note(id, reason);
                return Step::Wrap;
            }
        };
        let end = start + take;
        let height: f32 = lines[start..end].iter().map(|line| line.height).sum();
        self.fragments.push(Fragment {
            node: id,
            x,
            y: self.y + self.shift,
            height,
            kind: FragmentKind::Lines {
                lines: start..end,
                forced: fit == 0,
            },
        });
        self.y += height;
        self.placed += 1;
        if end >= lines.len() {
            self.y += own_tail;
            self.close_box(box_index, true);
            Step::Done
        } else {
            self.close_box(box_index, false);
            Step::Split(Cont::Lines { next: end })
        }
    }

    /// The space before child `index` in the continuous layout.
    fn spacing(&self, head: f32, children: &[BoxId], index: usize) -> f32 {
        let child = &self.tree.node(children[index]).layout;
        let previous_bottom = match index.checked_sub(1) {
            Some(previous) => {
                let previous = &self.tree.node(children[previous]).layout;
                previous.location.y + previous.size.height
            }
            None => head,
        };
        child.location.y - previous_bottom
    }

    fn place_children(
        &mut self,
        id: BoxId,
        x: f32,
        children: &[BoxId],
        cont: Option<Cont>,
        tail: f32,
    ) -> Step {
        let flow = &self.tree.node(id).flow;
        let (mut index, mut child_cont, fresh) = match cont {
            Some(Cont::Children { index, child }) => (index, child.map(|child| *child), false),
            _ => (0, None, true),
        };
        let top = self.y + self.shift;
        let box_index = self.open_box(id, x, fresh);
        if fresh {
            self.y += flow.head;
        }
        // Children finished in this call, so a break can move back over
        // `avoid` breaks before them.
        let mut finished: Vec<Finished> = Vec::new();
        let step = loop {
            let Some(&child) = children.get(index) else {
                self.y += flow.tail;
                self.close_box(box_index, true);
                break Step::Done;
            };
            let child_node = self.tree.node(child);
            let is_last = index + 1 == children.len();
            let child_tail = if is_last { flow.tail + tail } else { 0.0 };
            let child_fresh = child_cont.is_none();
            // Taken before the spacing, so a child that moves on leaves none behind.
            let checkpoint = self.checkpoint();
            if child_fresh {
                if child_node.flow.break_before.is_forced() && self.placed > 0 {
                    self.force_break(child_node.flow.break_before);
                    self.close_box(box_index, false);
                    break Step::Split(Cont::Children { index, child: None });
                }
                self.space(self.spacing(flow.head, children, index));
            }
            let was_empty = self.placed == 0;
            let resume = child_cont.clone();
            let child_x = x + child_node.layout.location.x;
            match self.place(child, child_x, child_cont.take(), child_tail) {
                Step::Done => {
                    finished.push(Finished {
                        index,
                        checkpoint,
                        // Moving the first content of a page gains nothing.
                        movable: child_fresh && !was_empty,
                    });
                    let next = children.get(index + 1).map(|next| self.tree.node(*next));
                    if let Some(next) = next
                        && let rule = child_node.flow.break_after.join(next.flow.break_before)
                        && rule.is_forced()
                    {
                        self.force_break(rule);
                        self.close_box(box_index, false);
                        break Step::Split(Cont::Children {
                            index: index + 1,
                            child: None,
                        });
                    }
                    index += 1;
                }
                Step::Split(rest) => {
                    self.close_box(box_index, false);
                    break Step::Split(Cont::Children {
                        index,
                        child: Some(Box::new(rest)),
                    });
                }
                Step::Wrap if !child_fresh => {
                    // A continuation that cannot go on keeps its state.
                    self.retreat(checkpoint);
                    self.close_box(box_index, false);
                    break Step::Split(Cont::Children {
                        index,
                        child: resume.map(Box::new),
                    });
                }
                Step::Wrap => {
                    self.retreat(checkpoint);
                    let target = self.move_back(children, &finished, index);
                    if finished.iter().any(|done| done.index < target) || !fresh {
                        self.close_box(box_index, false);
                        break Step::Split(Cont::Children {
                            index: target,
                            child: None,
                        });
                    }
                    break Step::Wrap;
                }
            }
        };
        if fresh && !matches!(step, Step::Wrap) {
            self.place_hoisted(id, x, top);
        }
        step
    }

    /// The first child for the next page when child `index` cannot start
    /// on this one: the break moves back over `avoid` breaks (keep with
    /// next, break before avoid) while the child before it can move, and
    /// placement is undone back to there.
    fn move_back(&mut self, children: &[BoxId], finished: &[Finished], index: usize) -> usize {
        let mut target = index;
        while let Some(previous) = finished.iter().rev().find(|done| done.index + 1 == target) {
            let between = self
                .tree
                .node(children[previous.index])
                .flow
                .break_after
                .join(self.tree.node(children[target]).flow.break_before);
            if between != Break::Avoid || !previous.movable {
                break;
            }
            target = previous.index;
            self.retreat(previous.checkpoint);
            self.note(children[target], WrapReason::KeepWithNext);
        }
        target
    }

    fn place_bands(
        &mut self,
        id: BoxId,
        x: f32,
        bands: &[Band],
        cont: Option<Cont>,
        tail: f32,
    ) -> Step {
        let flow = &self.tree.node(id).flow;
        let (start, fresh) = match cont {
            Some(Cont::Bands { next }) => (next, false),
            _ => (0, true),
        };
        let top = self.y + self.shift;
        let box_index = self.open_box(id, x, fresh);
        if fresh {
            self.y += flow.head;
        }
        let mut placed_any = false;
        for (index, band) in bands.iter().enumerate().skip(start) {
            let previous_bottom = match index.checked_sub(1).and_then(|i| bands.get(i)) {
                Some(previous) => previous.bottom,
                None => flow.head,
            };
            let before_spacing = self.y;
            self.space(band.top - previous_bottom);
            let height = band.bottom - band.top;
            let needed = if index + 1 == bands.len() {
                height + flow.tail + tail
            } else {
                height
            };
            let fits = self.fits(needed);
            if !fits {
                if self.placed > 0 {
                    self.note(
                        band.items.first().copied().unwrap_or(id),
                        WrapReason::DoesNotFit,
                    );
                    self.y = before_spacing;
                    if placed_any || !fresh {
                        self.close_box(box_index, false);
                        if fresh {
                            self.place_hoisted(id, x, top);
                        }
                        return Step::Split(Cont::Bands { next: index });
                    }
                    return Step::Wrap;
                }
                self.note(
                    band.items.first().copied().unwrap_or(id),
                    WrapReason::ForcedOversize,
                );
            }
            for &item in &band.items {
                let item_node = self.tree.node(item);
                let (dx, dy) = item_node.flow.offset;
                self.fragments.push(Fragment {
                    node: item,
                    x: x + item_node.layout.location.x + dx,
                    y: self.y + self.shift + dy + (item_node.layout.location.y - band.top),
                    height: item_node.layout.size.height,
                    kind: FragmentKind::Atomic { forced: !fits },
                });
            }
            self.y += height;
            self.placed += 1;
            placed_any = true;
        }
        self.y += flow.tail;
        self.close_box(box_index, true);
        if fresh {
            self.place_hoisted(id, x, top);
        }
        Step::Done
    }
}
