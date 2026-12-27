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
//! - A box with `columns` fills the columns of a page one after the other,
//!   each like a small page (`columns`): the rules above apply to columns as
//!   they do to pages.
//! - Each page's content area is its template's content box minus the
//!   space reserved for the page's header and footer (`template`). The last
//!   page of a template takes the `last` variant: when its content does not
//!   fit that variant's area, the page ends where that area would end and
//!   the rest continues on a new last page.

use std::ops::Range;

use super::flow::EPSILON;
use super::table::PlacedRow;
use super::template::{Area, PageLook, Place};
use super::tree::{BoxId, BoxTree, Break, PageTemplate};

mod columns;
mod place;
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
    /// The lines of a table with collapsed borders (`node`) around the rows
    /// it has on this page.
    TableLines(Box<[PlacedRow]>),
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

/// Where a box continues on the next page or in the next column.
#[derive(Debug, Clone, PartialEq)]
enum Cont {
    /// A block flow, flex column or box with columns: the next child and that
    /// child's own continuation if it was split.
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
    progress: &Progress,
) -> Result<Pagination, Error> {
    let mut paginator = Paginator::new(tree, ForcedBreaks::All);
    let mut pages: Vec<Page> = Vec::new();
    // The break before the next page, which may ask for a blank one.
    let mut break_before = Break::Auto;
    for (index, template) in tree.templates.iter().enumerate() {
        let variants = &template.variants;
        let root = &tree.node(template.root).flow;
        break_before = break_before.join(root.break_before);
        let mut cont = None;
        let mut first = true;
        let mut top = PageTop::Forced;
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
            let mut step = paginator.fill(number, template, area, top, cont.take());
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
                    step = paginator.fill(number, template, last_area, top, start.clone());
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
                        step = paginator.fill(number, template, limited, top, start);
                    }
                }
            }
            let progressed = paginator.placed > 0;
            let forced_break = paginator.forced_break.take();
            top = PageTop::after(forced_break);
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

/// The forced breaks that apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ForcedBreaks {
    All,
    /// Those to the next column: the content stays on one page.
    Columns,
    /// None in the last column of such content.
    None,
}

/// What comes before the top of a page or column, which decides about the
/// spacing of the first box on it (CSS Fragmentation 3, §5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PageTop {
    /// The start of the content or a forced break: spacing is kept.
    Forced,
    /// A forced break to the next column: only the margin of the box itself
    /// is kept.
    ForcedColumn,
    /// An unforced break: spacing is dropped.
    Unforced,
}

impl PageTop {
    fn after(forced_break: Option<Break>) -> Self {
        match forced_break {
            None => Self::Unforced,
            Some(Break::Column) => Self::ForcedColumn,
            Some(_) => Self::Forced,
        }
    }
}

struct Paginator<'t> {
    tree: &'t BoxTree,
    /// Index of the page being filled.
    page: usize,
    /// How tall the content area of the page is.
    page_height: f32,
    /// The content area of the page, or the column of it being filled.
    top: f32,
    bottom: f32,
    y: f32,
    /// Lines and atomic boxes placed on the page; boxes that only started
    /// do not count, so "nothing placed yet" decides when to force content.
    placed: usize,
    /// How many of them were placed before the column being filled.
    placed_before: usize,
    /// The next page has taller columns than this one, since there is
    /// content above them here.
    has_taller_columns: bool,
    /// What the page or column follows.
    page_top: PageTop,
    /// The forced break that ends the page or column, if one does.
    forced_break: Option<Break>,
    forced_breaks: ForcedBreaks,
    /// How often content was forced or split against a rule that keeps it
    /// together, or a forced break had nowhere to go on.
    broken_rules: usize,
    /// Vertical offset of enclosing relatively positioned boxes.
    shift: f32,
    fragments: Vec<Fragment>,
    diagnostics: Vec<Diagnostic>,
}

impl<'t> Paginator<'t> {
    fn new(tree: &'t BoxTree, forced_breaks: ForcedBreaks) -> Self {
        Self {
            tree,
            page: 0,
            page_height: 0.0,
            top: 0.0,
            bottom: 0.0,
            y: 0.0,
            placed: 0,
            placed_before: 0,
            has_taller_columns: false,
            page_top: PageTop::Forced,
            forced_break: None,
            forced_breaks,
            broken_rules: 0,
            shift: 0.0,
            fragments: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    /// Fills page `page` with `template`'s content from `cont` within `area`.
    fn fill(
        &mut self,
        page: usize,
        template: &PageTemplate,
        area: Area,
        page_top: PageTop,
        cont: Option<Cont>,
    ) -> Step {
        self.page = page;
        self.page_height = area.bottom - area.top;
        self.top = area.top;
        self.bottom = area.bottom;
        self.y = area.top;
        self.placed = 0;
        self.page_top = page_top;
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

    /// Ends the page or column with a forced break. The cells of a split row
    /// can each ask for one.
    fn force_break(&mut self, rule: Break) {
        self.forced_break = Some(self.forced_break.map_or(rule, |other| other.join(rule)));
    }

    /// Whether `rule` ends the page or column.
    fn forces(&mut self, rule: Break) -> bool {
        if self.forced_breaks == ForcedBreaks::None && rule == Break::Column {
            self.broken_rules += 1;
        }
        self.would_force(rule)
    }

    /// [`Self::forces`] before anything is placed.
    fn would_force(&self, rule: Break) -> bool {
        match self.forced_breaks {
            ForcedBreaks::All => rule.is_forced(),
            ForcedBreaks::Columns => rule == Break::Column,
            ForcedBreaks::None => false,
        }
    }

    /// Whether content that does not fit may go on in the next column or on
    /// the next page. The first content of a page has to be placed.
    fn can_move(&self) -> bool {
        self.placed > self.placed_before || self.has_taller_columns
    }

    /// Whether content `height` tall that may move fits there.
    fn fits_next(&self, height: f32) -> bool {
        self.placed > self.placed_before && height <= self.bottom - self.top + EPSILON
            || self.has_taller_columns && height <= self.page_height + EPSILON
    }

    fn note(&mut self, node: BoxId, reason: WrapReason) {
        self.broken_rules += usize::from(matches!(
            reason,
            WrapReason::ForcedOversize | WrapReason::KeepTogetherTooTall
        ));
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
        if !(self.page_top == PageTop::Unforced && self.at_page_top()) {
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
}
