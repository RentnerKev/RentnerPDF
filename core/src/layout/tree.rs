//! The box tree: one node per page and content node of the IR, in an index
//! arena (D-11) built in document pre-order, so a parent's id is always
//! smaller than its children's.

use std::borrow::Cow;
use std::hash::Hasher;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use super::box_style::{BoxStyle, Display, NodeRole, StyleInput, convert};
use super::fields::{FieldText, ResolvedText, Segment, estimate};
use super::flow::Flow;
use super::geometry::Layout;
use super::image::{ImageLeaf, Natural};
use super::inline::{InlineContent, InlinePaint, InlineTagKind, InlineTagNode};
use super::paint_style::{Decoration, fill};
use super::shaping::{ShapeJob, shape_all};
use super::sizing::LayoutCaches;
use super::structure::BoxTag;
use super::table::TableBox;
use super::template::{Numbering, Region, Slots, TemplateLetterhead, Variants};
use super::text::{PreparedParagraph, Shaped, TextLeaf, prepare_paragraph};
use crate::assets::Assets;
use crate::display::Fill;
use crate::error::{Error, ErrorCode};
use crate::hash::{FxHashMap, FxHasher};
use crate::ir::{
    Document, Letterhead, MarkerSet, Node, PageNumberFormat, Placeholder, RegionKind, TextContent,
    TextPart, VariantKind,
};
use crate::navigation::{self, Navigation};
use crate::parallel::Parallel;
use crate::style::{
    BreakBetween, BreakInside, ComputedId, ComputedStyle, Direction, DocumentStyles, Gradient,
    LengthOrAuto, NodeStyle, ObjectFit, ObjectPosition, PageStyle, Position, Rgba, StylePools,
    StyledInline, TextStyleId,
};
use crate::text::{FontRegistry, TextContext, Typesetter};

type MarkerAssignment = (usize, Arc<str>);

/// Index of a node in the [`BoxTree`] arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BoxId(NonZeroU32);

impl BoxId {
    pub(super) fn index(self) -> usize {
        (self.0.get() - 1) as usize
    }

    pub(super) fn from_index(index: usize) -> Self {
        let encoded = u32::try_from(index)
            .ok()
            .and_then(|index| NonZeroU32::new(index.checked_add(1)?));
        Self(encoded.unwrap_or(NonZeroU32::MAX))
    }
}

/// A break opportunity's rule between two siblings (CSS `break-before` /
/// `break-after`), reduced to what paged media needs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Break {
    #[default]
    Auto,
    Avoid,
    Page,
    /// A page break after which the content goes on with a left page, one
    /// with an even number in the document.
    Left,
    /// The same with a right page, one with an odd number.
    Right,
}

impl Break {
    fn from_style(value: Option<BreakBetween>) -> Self {
        match value {
            None | Some(BreakBetween::Auto | BreakBetween::Column) => Self::Auto,
            Some(BreakBetween::Avoid | BreakBetween::AvoidPage) => Self::Avoid,
            Some(BreakBetween::Page | BreakBetween::All) => Self::Page,
            Some(BreakBetween::Left) => Self::Left,
            Some(BreakBetween::Right) => Self::Right,
        }
    }

    /// What this rule and `later`, that of a box further on in the document,
    /// ask for at the same break opportunity: a forced break wins over
    /// `avoid`, which wins over `auto`. A break to a left or right page wins
    /// over a plain one, and the later of two such breaks over the earlier
    /// (CSS Fragmentation 3, §4.1).
    pub(super) fn join(self, later: Self) -> Self {
        match (self, later) {
            (_, Self::Left | Self::Right) => later,
            (Self::Left | Self::Right, _) => self,
            (Self::Page, _) | (_, Self::Page) => Self::Page,
            (Self::Avoid, _) | (_, Self::Avoid) => Self::Avoid,
            (Self::Auto, Self::Auto) => Self::Auto,
        }
    }

    pub(super) fn is_forced(self) -> bool {
        matches!(self, Self::Page | Self::Left | Self::Right)
    }

    /// Whether the content after this break may go on with a page that has
    /// an `odd` number in the document, or needs a blank one before it.
    pub(super) fn allows_page(self, odd: bool) -> bool {
        match self {
            Self::Left => !odd,
            Self::Right => odd,
            Self::Auto | Self::Avoid | Self::Page => true,
        }
    }
}

/// Fragmentation properties of one box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Breaks {
    pub(super) before: Break,
    pub(super) after: Break,
    /// `break-inside: avoid`: keep the box on one page if it fits on one.
    pub(super) avoid_inside: bool,
    pub(super) widows: u16,
    pub(super) orphans: u16,
}

impl Breaks {
    fn from_style(style: &NodeStyle, computed: &ComputedStyle) -> Self {
        Self {
            before: Break::from_style(computed.break_before),
            after: Break::from_style(computed.break_after),
            avoid_inside: matches!(
                computed.break_inside,
                Some(BreakInside::Avoid | BreakInside::AvoidPage)
            ),
            widows: style.widows,
            orphans: style.orphans,
        }
    }
}

pub(super) enum BoxKind {
    /// A page box or view: its children are laid out by its display type.
    Container,
    /// A text node: index into [`BoxTree::texts`].
    Text(u32),
    /// An image node: an atomic replaced box.
    Image(Box<ImageLeaf>),
    /// A table node: its children are its rows in visual order, laid out
    /// by the table algorithm (`layout/table`).
    Table(Box<TableBox>),
}

/// Inline storage for small child lists (up to 5 on 64-bit, up to 2 on 32-bit
/// WASM) at the exact size of `Vec<BoxId>`, avoiding heap allocations for
/// single-child table cells and small containers.
#[derive(Clone, Default)]
pub(super) enum BoxChildren {
    #[default]
    Empty,
    One(BoxId),
    Two([BoxId; 2]),
    #[cfg(not(target_pointer_width = "32"))]
    Three([BoxId; 3]),
    #[cfg(not(target_pointer_width = "32"))]
    Four([BoxId; 4]),
    #[cfg(not(target_pointer_width = "32"))]
    Five([BoxId; 5]),
    Many(Box<[BoxId]>),
}

const _: () = assert!(std::mem::size_of::<BoxChildren>() <= std::mem::size_of::<Vec<BoxId>>());

impl BoxChildren {
    pub(super) fn as_slice(&self) -> &[BoxId] {
        match self {
            Self::Empty => &[],
            Self::One(id) => std::slice::from_ref(id),
            Self::Two(ids) => ids,
            #[cfg(not(target_pointer_width = "32"))]
            Self::Three(ids) => ids,
            #[cfg(not(target_pointer_width = "32"))]
            Self::Four(ids) => ids,
            #[cfg(not(target_pointer_width = "32"))]
            Self::Five(ids) => ids,
            Self::Many(ids) => ids,
        }
    }
}

impl std::ops::Deref for BoxChildren {
    type Target = [BoxId];

    fn deref(&self) -> &[BoxId] {
        self.as_slice()
    }
}

impl<'a> IntoIterator for &'a BoxChildren {
    type Item = &'a BoxId;
    type IntoIter = std::slice::Iter<'a, BoxId>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl FromIterator<BoxId> for BoxChildren {
    fn from_iter<T: IntoIterator<Item = BoxId>>(iter: T) -> Self {
        let mut iter = iter.into_iter();
        let Some(a) = iter.next() else {
            return Self::Empty;
        };
        let Some(b) = iter.next() else {
            return Self::One(a);
        };
        let Some(c) = iter.next() else {
            return Self::Two([a, b]);
        };
        #[cfg(target_pointer_width = "32")]
        {
            let (lower, _) = iter.size_hint();
            let mut vec = Vec::with_capacity(3 + lower);
            vec.extend([a, b, c]);
            vec.extend(iter);
            Self::Many(vec.into_boxed_slice())
        }
        #[cfg(not(target_pointer_width = "32"))]
        {
            let Some(d) = iter.next() else {
                return Self::Three([a, b, c]);
            };
            let Some(e) = iter.next() else {
                return Self::Four([a, b, c, d]);
            };
            let Some(f) = iter.next() else {
                return Self::Five([a, b, c, d, e]);
            };
            let (lower, _) = iter.size_hint();
            let mut vec = Vec::with_capacity(6 + lower);
            vec.extend([a, b, c, d, e, f]);
            vec.extend(iter);
            Self::Many(vec.into_boxed_slice())
        }
    }
}

pub(super) struct BoxNode {
    /// Sizing properties for this node; lengths are resolved to points, `%`
    /// and `calc()` stay relative. Boxes converted from the same inputs
    /// share one style (a data table's cells of one column, for example),
    /// so a box costs a pointer instead of a whole layout style.
    pub(super) style: Rc<BoxStyle>,
    pub(super) kind: BoxKind,
    /// Children in layout order: document order, sorted by `order` in flex
    /// and grid containers. Absolutely positioned and `display: none`
    /// children are included; sizing skips them in normal flow.
    pub(super) children: BoxChildren,
    pub(super) parent: Option<BoxId>,
    /// Position among the IR parent's children (the page index for roots),
    /// for IR paths in errors and diagnostics.
    pub(super) child_index: u32,
    /// Vertical offset of the in-flow children when painting: the free
    /// space above a table cell's content (`vertical-align`).
    pub(super) content_offset: f32,
    pub(super) breaks: Breaks,
    /// Background and borders; `None` when the box paints neither, as
    /// most boxes do.
    pub(super) decoration: Option<Rc<Decoration>>,
    pub(super) font_size: f32,
    /// Unrounded layout, relative to the parent's border box
    /// (relative to the containing block for absolutely positioned boxes).
    pub(super) layout: Layout,
    /// How pagination treats the box; set after sizing.
    pub(super) flow: Flow,
    /// Whether the box or a descendant sets markers or has text with
    /// placeholders, so the walk after pagination visits it.
    pub(super) dynamic: bool,
    /// Whether the box or one in it has an aspect ratio, hidden boxes and
    /// positioned ones inside aside: its width can depend on its height.
    pub(super) holds_ratio: bool,
    extras: Option<Box<BoxExtras>>,
}

/// Properties used by relatively few nodes. Allocate them on first use.
#[derive(Default)]
struct BoxExtras {
    /// Absolutely positioned boxes whose containing block this node is.
    hoisted: Vec<BoxId>,
    nav: Option<Box<Navigation>>,
    markers: Option<Box<[MarkerAssignment]>>,
    /// Tagged documents: the role, alt text, language and header scope of
    /// the box's IR node; `None` for generated boxes and untagged documents.
    tag: Option<Box<BoxTag>>,
    relative: Option<Box<[LengthOrAuto; 4]>>,
    /// IR path suffix used by generated boxes.
    generated: Option<&'static str>,
}

impl BoxNode {
    fn extras_mut(&mut self) -> &mut BoxExtras {
        self.extras.get_or_insert_with(Box::default)
    }

    pub(super) fn nav(&self) -> Option<&Navigation> {
        self.extras.as_ref()?.nav.as_deref()
    }

    pub(super) fn tag(&self) -> Option<&BoxTag> {
        self.extras.as_ref()?.tag.as_deref()
    }

    pub(super) fn markers(&self) -> Option<&[MarkerAssignment]> {
        self.extras.as_ref()?.markers.as_deref()
    }

    pub(super) fn relative(&self) -> Option<&[LengthOrAuto; 4]> {
        self.extras.as_ref()?.relative.as_deref()
    }

    pub(super) fn generated(&self) -> Option<&'static str> {
        self.extras.as_ref()?.generated
    }

    pub(super) fn hoisted(&self) -> &[BoxId] {
        self.extras.as_ref().map_or(&[], |extras| &extras.hoisted)
    }

    pub(super) fn clear_hoisted(&mut self) {
        if let Some(extras) = &mut self.extras {
            extras.hoisted.clear();
        }
    }

    pub(super) fn extend_hoisted(&mut self, hoisted: &[BoxId]) {
        if !hoisted.is_empty() {
            self.extras_mut().hoisted.extend_from_slice(hoisted);
        }
    }

    pub(super) fn is_out_of_flow(&self) -> bool {
        self.style.position == Position::Absolute
    }

    pub(super) fn is_hidden(&self) -> bool {
        self.style.display == Display::None
    }

    /// Whether the box is painted as a group with an opacity below 1.
    pub(super) fn has_opacity(&self) -> bool {
        self.style.opacity < 1.0
    }

    pub(super) fn text_index(&self) -> Option<u32> {
        match self.kind {
            BoxKind::Text(index) => Some(index),
            BoxKind::Container | BoxKind::Image(_) | BoxKind::Table(_) => None,
        }
    }

    pub(super) fn is_text(&self) -> bool {
        matches!(self.kind, BoxKind::Text(_))
    }

    pub(super) fn table(&self) -> Option<&TableBox> {
        match &self.kind {
            BoxKind::Table(table) => Some(table),
            BoxKind::Container | BoxKind::Text(_) | BoxKind::Image(_) => None,
        }
    }
}

/// One page template: the IR page whose content flows over as many pages of
/// this size as it needs.
pub(super) struct PageTemplate {
    pub(super) root: BoxId,
    /// One past the last content node, before any header or footer nodes.
    pub(super) content_end: usize,
    pub(super) width: f32,
    pub(super) height: f32,
    /// Top and bottom of the page's content box (inside the page padding);
    /// headers and footers take their space from it.
    pub(super) content_top: f32,
    pub(super) content_bottom: f32,
    pub(super) background: Option<Fill>,
    /// Painted over the background color, once per page.
    pub(super) gradient: Option<Arc<Gradient>>,
    /// The opacity of each page with everything on it.
    pub(super) opacity: f32,
    /// How far content, headers and footers move right on even pages of the
    /// document when the template mirrors its margins (`mirrorMargins`):
    /// the right padding minus the left one; 0 otherwise.
    pub(super) mirror_shift: f32,
    /// Headers, footers and letterheads of the template and its variants.
    pub(super) variants: Variants,
    pub(super) numbering: Numbering,
}

pub(super) struct BoxTree {
    pub(super) nodes: Vec<BoxNode>,
    /// Text leaves stored flat in an arena so large tables avoid one heap
    /// allocation and free per cell.
    pub(super) texts: Vec<TextLeaf>,
    pub(super) templates: Vec<PageTemplate>,
    /// Headers and footers of every template, in template order.
    pub(super) regions: Vec<Region>,
    pub(super) letterheads: Vec<TemplateLetterhead>,
    /// Names of the running markers that nodes set or placeholders show.
    pub(super) marker_names: Vec<String>,
    /// The first value set for each marker in document order: the estimate
    /// placeholders are measured with before pagination.
    pub(super) marker_first_values: Vec<Option<Arc<str>>>,
    pub(super) max_text_bytes: usize,
    /// Texts with placeholders in the content (not in headers or footers).
    pub(super) body_fields: Vec<BoxId>,
    /// Texts with page references, including those in page regions.
    pub(super) reference_fields: Vec<BoxId>,
    /// Whether the content sets markers or has texts with placeholders.
    pub(super) has_dynamic_content: bool,
    /// The measurement cache of every box, by box index, while the
    /// layout passes run (`BoxTree::create_caches`, `BoxTree::drop_caches`);
    /// a box without one is measured anew.
    pub(super) caches: LayoutCaches,
    /// Whether any box has a size that takes measuring its content once
    /// more (an aspect ratio, `min-h-fit`).
    pub(super) has_content_sizes: bool,
    /// Whether painting records where the elements with an `id` or `data-*`
    /// attributes are. Only a live preview needs it.
    pub(super) records_elements: bool,
}

impl BoxTree {
    /// Builds the tree for `document`, shapes every text node and sizes
    /// image nodes from their headers in `images`. The texts are shaped
    /// after the tree is built, in parallel on `parallel`, and set in
    /// document order, so the first error in document order is reported
    /// whatever the thread count.
    pub(super) fn build(
        document: &Document,
        styles: &DocumentStyles,
        text: TextContext<'_>,
        parallel: Parallel<'_>,
        assets: &Assets,
    ) -> Result<Self, Error> {
        let mut builder = Builder {
            pools: &styles.pools,
            tree: Self {
                nodes: Vec::with_capacity(styles.box_count),
                texts: Vec::new(),
                templates: Vec::with_capacity(document.pages.len()),
                regions: Vec::new(),
                letterheads: Vec::new(),
                marker_names: Vec::new(),
                marker_first_values: Vec::new(),
                max_text_bytes: text.limits.max_text_bytes,
                body_fields: Vec::new(),
                reference_fields: Vec::new(),
                has_dynamic_content: false,
                caches: LayoutCaches::default(),
                has_content_sizes: false,
                records_elements: false,
            },
            typesetter: Typesetter::new(text),
            text,
            fonts: text.fonts,
            assets,
            pending: Vec::new(),
            names: FxHashMap::default(),
            template: 0,
            region: None,
            fields: Vec::new(),
            tagged: document.is_tagged(),
            box_styles: FxHashMap::default(),
            languages: FxHashMap::default(),
            paragraphs: FxHashMap::default(),
            gradients: FxHashMap::default(),
        };
        for (index, (page, page_style)) in document.pages.iter().zip(&styles.pages).enumerate() {
            builder.page(index, page, page_style, document.meta.lang.as_deref())?;
        }
        builder.shape_pending(parallel)?;
        builder.estimate_fields()?;
        Ok(builder.tree)
    }

    pub(super) fn node(&self, id: BoxId) -> &BoxNode {
        &self.nodes[id.index()]
    }

    pub(super) fn node_mut(&mut self, id: BoxId) -> &mut BoxNode {
        &mut self.nodes[id.index()]
    }

    pub(super) fn push_text(&mut self, leaf: TextLeaf) -> Result<u32, Error> {
        let index = u32::try_from(self.texts.len())
            .map_err(|_| Error::new(ErrorCode::LimitExceeded, "too many text boxes"))?;
        self.texts.push(leaf);
        Ok(index)
    }

    #[inline]
    pub(super) fn text(&self, id: BoxId) -> Option<&TextLeaf> {
        self.node(id)
            .text_index()
            .map(|index| &self.texts[index as usize])
    }

    #[inline]
    pub(super) fn text_mut(&mut self, id: BoxId) -> Option<&mut TextLeaf> {
        let index = self.node(id).text_index()?;
        Some(&mut self.texts[index as usize])
    }

    #[inline]
    pub(super) fn text_at(&self, index: u32) -> &TextLeaf {
        &self.texts[index as usize]
    }

    /// The IR path of a node, for example `pages[0].children[2].children[1]`.
    /// Generated boxes and their descendants get the path of the IR node
    /// they come from with a suffix, for example `….runningTotals`.
    pub(super) fn path(&self, id: BoxId) -> String {
        // Collected from `id` up to its page root.
        let mut steps = Vec::new();
        let mut current = id;
        loop {
            let node = self.node(current);
            let mut parent = node.parent;
            match node.generated() {
                Some(DATA_ROW) => {
                    steps.push(PathStep::Named(format!(".rows[{}]", node.child_index)))
                }
                Some(CUSTOM_CELL) => {
                    let row = parent.map(|row| self.node(row));
                    steps.push(PathStep::Named(format!(
                        ".columns[{}].cells[{}]",
                        node.child_index,
                        row.map_or(0, |row| row.child_index)
                    )));
                    parent = row.and_then(|row| row.parent);
                }
                Some(suffix) => {
                    steps.clear();
                    steps.push(PathStep::Suffix(suffix));
                }
                None => steps.push(PathStep::Child(node.child_index)),
            }
            match parent {
                Some(parent) => current = parent,
                None => break,
            }
        }
        let mut steps = steps.into_iter().rev();
        let root_index = match steps.next() {
            Some(PathStep::Child(index)) => index,
            _ => 0,
        };
        let mut path = match self.region_of_root(current) {
            Some(region) => {
                // The region's node is the implicit root's only child.
                steps.next();
                region.path.clone()
            }
            None => format!("pages[{root_index}]"),
        };
        for step in steps {
            match step {
                PathStep::Child(index) => path.push_str(&format!(".children[{index}]")),
                PathStep::Named(named) => path.push_str(&named),
                PathStep::Suffix(suffix) => path.push_str(suffix),
            }
        }
        path
    }

    /// The IR path of child `index` of `parent`.
    pub(super) fn child_path(&self, parent: BoxId, index: usize) -> String {
        match self.region_of_root(parent) {
            Some(region) => region.path.clone(),
            None => format!("{}.children[{index}]", self.path(parent)),
        }
    }
}

/// `generated` of a data row in a table whose element rows take
/// `children`: its path is `.rows[index]`, its child index the body row.
pub(super) const DATA_ROW: &str = ".rows";

/// `generated` of a custom cell (`columns[col].cells[row]`): its child
/// index is the column, its row's the body row.
pub(super) const CUSTOM_CELL: &str = ".cells";

/// A step of an IR path.
enum PathStep {
    Child(u32),
    Named(String),
    /// Ends the path: `.value`, `.columns`, `.totals` or `.runningTotals`.
    Suffix(&'static str),
}

mod table;

#[derive(Clone, Copy)]
struct InlineParent<'a> {
    tag: Option<u32>,
    paint: usize,
    link: Option<u32>,
    element: Option<u32>,
    lang: Option<&'a str>,
    path: &'a str,
}

struct Builder<'a> {
    pools: &'a StylePools,
    tree: BoxTree,
    typesetter: Typesetter<'a>,
    text: TextContext<'a>,
    fonts: &'a FontRegistry,
    assets: &'a Assets<'a>,
    /// Text leaves to shape once the tree is built, in document order.
    pending: Vec<PendingText<'a>>,
    /// Marker names to their index.
    names: FxHashMap<String, usize>,
    /// The template being built.
    template: usize,
    /// The region being built, if any.
    region: Option<usize>,
    /// Every text with placeholders, shaped with estimates after the build.
    fields: Vec<BoxId>,
    /// Whether boxes get the [`BoxTag`]s of their nodes.
    pub(super) tagged: bool,
    /// Converted layout styles by their document-local inputs.
    box_styles: FxHashMap<StyleKey, Rc<BoxStyle>>,
    /// Effective languages are interned once to keep paragraph lookups allocation-free.
    languages: FxHashMap<Box<str>, usize>,
    paragraphs: FxHashMap<(TextStyleId, usize), Arc<PreparedParagraph>>,
    gradients: FxHashMap<GradientKey, Option<Arc<Gradient>>>,
}

/// What a gradient depends on besides the box: the computed style, the text
/// color and the font size.
type GradientKey = (ComputedId, [u32; 5]);

/// Pre-resolved box node properties reused across repeated data-table rows.
struct PreparedBox {
    style: Rc<BoxStyle>,
    breaks: Breaks,
    decoration: Option<Rc<Decoration>>,
    font_size: f32,
    relative: Option<[LengthOrAuto; 4]>,
}

/// The inputs of [`convert`] besides page roots' sizes: the computed style
/// ID, the font size that em resolves against, the role, and the direction.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct StyleKey {
    computed: ComputedId,
    font_size: u32,
    role: u8,
    direction: Direction,
}

/// A text leaf waiting for its text to be shaped.
struct PendingText<'a> {
    id: BoxId,
    text: Cow<'a, str>,
    /// Inline paragraphs: the end offset of each part in `text`.
    ends: Option<Box<[usize]>>,
    reuse: ShapeReuse,
    /// Where an error of the text points.
    at: PendingPath,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShapeReuse {
    Independent,
    GeneratedCell,
}

/// Group short repeats among the generated cells of large data tables.
/// A bounded 2-way set-associative table reuses hot repeats without wiping the
/// working set on unique IDs and stays O(1) even under adversarial inputs.
const SHAPE_SHARE_MIN_JOBS: usize = 128;
const SHAPE_SHARE_MAX_BYTES: usize = 128;
const SHAPE_SHARE_MAX_BUCKETS: usize = 4096;

#[derive(Clone, Copy)]
struct ShapeShareSlot<'a> {
    style: *const PreparedParagraph,
    text: &'a str,
    job: usize,
    hits: u8,
}

impl Default for ShapeShareSlot<'_> {
    fn default() -> Self {
        Self {
            style: std::ptr::null(),
            text: "",
            job: 0,
            hits: 0,
        }
    }
}

struct ShapeShareCache<'a> {
    slots: Vec<ShapeShareSlot<'a>>,
    bucket_mask: usize,
}

impl<'a> ShapeShareCache<'a> {
    fn new(expected_keys: usize) -> Self {
        let buckets = (expected_keys / 2)
            .next_power_of_two()
            .clamp(128, SHAPE_SHARE_MAX_BUCKETS);
        Self {
            slots: vec![ShapeShareSlot::default(); buckets * 2],
            bucket_mask: buckets - 1,
        }
    }

    #[inline]
    fn lookup_or_insert(
        &mut self,
        style: *const PreparedParagraph,
        text: &'a str,
        next_job: usize,
    ) -> Option<usize> {
        let mut hasher = FxHasher::default();
        hasher.write_usize(style as usize);
        hasher.write(text.as_bytes());
        let base = ((hasher.finish() as usize) & self.bucket_mask) * 2;
        let first = &mut self.slots[base];
        if first.style == style && first.text == text {
            first.hits = first.hits.saturating_add(1);
            return Some(first.job);
        }
        if first.style.is_null() {
            *first = ShapeShareSlot {
                style,
                text,
                job: next_job,
                hits: 0,
            };
            return None;
        }
        let second = &mut self.slots[base + 1];
        if second.style == style && second.text == text {
            second.hits = second.hits.saturating_add(1);
            return Some(second.job);
        }
        if second.style.is_null() {
            *second = ShapeShareSlot {
                style,
                text,
                job: next_job,
                hits: 0,
            };
            return None;
        }
        // Evict the colder way and gently age the survivor so chronological
        // repeats (like dates across a year) turn over without evicting hot
        // descriptions or accounts on single-use IDs.
        let (victim, survivor) = if self.slots[base].hits < self.slots[base + 1].hits {
            (base, base + 1)
        } else {
            (base + 1, base)
        };
        self.slots[survivor].hits = self.slots[survivor].hits.saturating_sub(1);
        self.slots[victim] = ShapeShareSlot {
            style,
            text,
            job: next_job,
            hits: 0,
        };
        None
    }
}

#[derive(Clone, Copy)]
enum PendingPath {
    /// Child `index` of `parent`: a text node.
    Child { parent: BoxId, index: usize },
    /// The parent's path: a generated text such as a table cell's value.
    Parent(BoxId),
}

impl Builder<'_> {
    fn page(
        &mut self,
        index: usize,
        page: &crate::ir::Page,
        style: &PageStyle,
        lang: Option<&str>,
    ) -> Result<(), Error> {
        self.template = index;
        let (width, height) = page.dimensions();
        let content_top = style.padding.top;
        let content_bottom = height - style.padding.bottom;
        let role = |min_height: f32| NodeRole::Root {
            width,
            padding_left: style.padding.left,
            padding_right: style.padding.right,
            min_height,
        };
        let root = self.push(
            &style.node,
            role((content_bottom - content_top).max(0.0)),
            None,
            index,
            BoxKind::Container,
        )?;
        let mut styles = style.nodes.iter();
        self.children(root, &page.children, &mut styles, lang)?;
        let content_end = self.tree.nodes.len();

        let mut variants = Variants {
            base: Slots {
                header: Some(None),
                footer: Some(None),
                letterhead: Some(self.letterhead(index, None, page.letterhead.as_ref())),
            },
            ..Variants::default()
        };
        for kind in VariantKind::ALL {
            let Some(variant) = page.variant(kind) else {
                continue;
            };
            let letterhead = variant
                .letterhead
                .get()
                .map(|letterhead| self.letterhead(index, Some(kind), letterhead));
            // Regions are filled in below, once they are built.
            let slots = Slots {
                header: variant.header.get().map(|_| None),
                footer: variant.footer.get().map(|_| None),
                letterhead,
            };
            match kind {
                VariantKind::First => variants.first = Some(slots),
                VariantKind::Odd => variants.odd = Some(slots),
                VariantKind::Even => variants.even = Some(slots),
                VariantKind::Last => variants.last = Some(slots),
            }
        }

        for ((slot, node), region_style) in page.regions().zip(&style.regions) {
            let region_root = self.push(
                &region_style.root,
                role(0.0),
                None,
                index,
                BoxKind::Container,
            )?;
            let region = self.tree.regions.len();
            self.tree.regions.push(Region {
                root: region_root,
                end: 0,
                kind: slot.kind,
                path: slot.path(index),
                layouts: 0,
                dynamic: false,
            });
            self.region = Some(region);
            let built = self.children(
                region_root,
                std::slice::from_ref(node),
                &mut region_style.nodes.iter(),
                lang,
            );
            self.region = None;
            built?;
            let end = self.tree.nodes.len();
            if let Some(entry) = self.tree.regions.get_mut(region) {
                entry.end = end;
            }
            let slots = match slot.variant {
                None => Some(&mut variants.base),
                Some(VariantKind::First) => variants.first.as_mut(),
                Some(VariantKind::Odd) => variants.odd.as_mut(),
                Some(VariantKind::Even) => variants.even.as_mut(),
                Some(VariantKind::Last) => variants.last.as_mut(),
            };
            if let Some(slots) = slots {
                match slot.kind {
                    RegionKind::Header => slots.header = Some(Some(region)),
                    RegionKind::Footer => slots.footer = Some(Some(region)),
                }
            }
        }

        let numbering = page.numbering.as_ref();
        let color = self.pools.color(style.node.color);
        let gradient = self.gradient(style.node.computed, color, style.node.font_size);
        self.tree.templates.push(PageTemplate {
            root,
            content_end,
            width,
            height,
            content_top,
            content_bottom,
            background: style.background.map(fill),
            gradient,
            opacity: self
                .pools
                .computed(style.node.computed)
                .opacity
                .unwrap_or(1.0),
            mirror_shift: if page.mirror_margins.unwrap_or(false) {
                style.padding.right - style.padding.left
            } else {
                0.0
            },
            variants,
            numbering: Numbering {
                start: numbering.and_then(|numbering| numbering.start),
                format: numbering
                    .and_then(|numbering| numbering.format)
                    .unwrap_or(PageNumberFormat::Decimal),
                labeled: numbering.is_some(),
            },
        });
        Ok(())
    }

    /// Registers a letterhead of template `index` (of `variant`, if any);
    /// `None` for none or a page the PDF does not have (decoding rejects it).
    fn letterhead(
        &mut self,
        index: usize,
        variant: Option<VariantKind>,
        letterhead: Option<&Letterhead>,
    ) -> Option<usize> {
        let letterhead = letterhead?;
        let page = letterhead.page.unwrap_or(0);
        let pdf = self.assets.pdf(letterhead.asset)?;
        let &(width, height) = pdf.pages.get(usize::try_from(page).ok()?)?;
        let path = match variant {
            None => format!("pages[{index}].letterhead"),
            Some(kind) => format!("pages[{index}].{}.letterhead", kind.name()),
        };
        self.tree.letterheads.push(TemplateLetterhead {
            asset: letterhead.asset,
            page,
            width,
            height,
            path,
        });
        Some(self.tree.letterheads.len() - 1)
    }

    /// The index of marker `name`.
    fn marker_name(&mut self, name: &str) -> usize {
        if let Some(&index) = self.names.get(name) {
            return index;
        }
        let index = self.tree.marker_names.len();
        self.tree.marker_names.push(name.to_owned());
        self.tree.marker_first_values.push(None);
        self.names.insert(name.to_owned(), index);
        index
    }

    /// Records the markers a content node sets; a marker without a value
    /// takes the node's text.
    fn markers(&mut self, id: BoxId, markers: &[MarkerSet], text: Option<&TextContent>) {
        if markers.is_empty() {
            return;
        }
        let mut set = Vec::with_capacity(markers.len());
        let mut literal = None;
        for marker in markers {
            let Some(value) = marker.value.as_deref().map(Arc::<str>::from).or_else(|| {
                text.map(|text| {
                    Arc::clone(literal.get_or_insert_with(|| Arc::from(text.literal())))
                })
            }) else {
                continue;
            };
            let name = self.marker_name(&marker.name);
            if let Some(first) = self.tree.marker_first_values.get_mut(name)
                && first.is_none()
            {
                *first = Some(value.clone());
            }
            set.push((name, value));
        }
        self.tree.node_mut(id).extras_mut().markers = Some(set.into_boxed_slice());
        self.mark_dynamic(id);
    }

    /// Marks `id` and its ancestors for the walk after pagination.
    fn mark_dynamic(&mut self, id: BoxId) {
        self.tree.has_dynamic_content = true;
        let mut current = Some(id);
        while let Some(id) = current {
            let node = self.tree.node_mut(id);
            if node.dynamic {
                break;
            }
            node.dynamic = true;
            current = node.parent;
        }
    }

    /// Marks `id`, which has an aspect ratio, and the boxes around it whose
    /// width can depend on that.
    fn mark_ratio(&mut self, id: BoxId) {
        let mut current = Some(id);
        while let Some(id) = current {
            let node = self.tree.node_mut(id);
            if node.holds_ratio || node.is_hidden() {
                break;
            }
            node.holds_ratio = true;
            current = node.parent.filter(|_| !node.is_out_of_flow());
        }
    }

    /// The segments of a text with placeholders, or `None` for plain text.
    fn segments(&mut self, text: &TextContent) -> Option<Box<[Segment]>> {
        let TextContent::Parts(parts) = text else {
            return None;
        };
        if !text.has_fields() {
            return None;
        }
        let mut segments = Vec::with_capacity(parts.len());
        for part in parts {
            segments.push(match part {
                TextPart::Text(literal) => Segment::Text(literal.clone()),
                TextPart::Field(field) => self.field_segment(field),
                TextPart::Span(_) => return None,
            });
        }
        Some(segments.into_boxed_slice())
    }

    fn field_segment(&mut self, field: &Placeholder) -> Segment {
        match field {
            Placeholder::PageNumber(field) => Segment::PageNumber(field.format),
            Placeholder::PageReference(field) => {
                Segment::PageReference(field.target.clone(), field.format, None)
            }
            Placeholder::TotalPages(field) => Segment::TotalPages(
                field.scope.unwrap_or_default(),
                field.format.unwrap_or_default(),
            ),
            Placeholder::Marker(field) => Segment::Marker(
                self.marker_name(&field.name),
                field.select.unwrap_or_default(),
            ),
        }
    }

    fn inline_parts<'s>(
        &mut self,
        content: &TextContent,
        output: &mut InlineContent,
        styles: &mut impl Iterator<Item = &'s StyledInline>,
        segments: &mut Vec<Segment>,
        parent: InlineParent<'_>,
    ) -> Result<(), Error> {
        let TextContent::Parts(parts) = content else {
            output.add_text(parent.tag, parent.paint, parent.link, parent.element)?;
            segments.push(Segment::Text(content.literal()));
            return Ok(());
        };
        for (index, part) in parts.iter().enumerate() {
            let segment = match part {
                TextPart::Text(text) => Segment::Text(text.clone()),
                TextPart::Field(Placeholder::PageReference(field)) => Segment::PageReference(
                    field.target.clone(),
                    field.format,
                    Some(format!("{}[{index}]", parent.path)),
                ),
                TextPart::Field(field) => self.field_segment(field),
                TextPart::Span(span) => {
                    let style = styles.next().ok_or_else(|| {
                        Error::new(ErrorCode::Internal, "inline styles are out of step")
                    })?;
                    let node = InlineTagNode::span(span, parent.tag);
                    let is_link = node.kind == InlineTagKind::Link;
                    let has_element = node.element.is_some();
                    let tag = output.add_tag(node)?;
                    let role = InlineTagKind::from_role(span.role.as_deref());
                    let child_tag = if is_link && role != InlineTagKind::Span {
                        output.add_tag(InlineTagNode {
                            parent: Some(tag),
                            kind: role,
                            lang: None,
                            link: None,
                            element: None,
                        })?
                    } else {
                        tag
                    };
                    let lang = span.lang.as_deref().or(parent.lang);
                    let paragraph = self.prepared_paragraph(style.text, lang);
                    let paint = output.styles.len();
                    let text = self.pools.text(style.text);
                    let font_size = paragraph.style.font_size;
                    output.styles.push(InlinePaint::span(
                        self.fonts,
                        text,
                        paragraph,
                        &output.styles,
                        parent.paint,
                        style,
                        self.gradient(style.computed, text.color, font_size),
                    ));
                    let path = format!("{}[{index}].text", parent.path);
                    self.inline_parts(
                        &span.text,
                        output,
                        styles,
                        segments,
                        InlineParent {
                            tag: Some(child_tag),
                            paint,
                            link: if is_link { Some(tag) } else { parent.link },
                            element: if has_element {
                                Some(tag)
                            } else {
                                parent.element
                            },
                            lang,
                            path: &path,
                        },
                    )?;
                    continue;
                }
            };
            output.add_text(parent.tag, parent.paint, parent.link, parent.element)?;
            segments.push(segment);
        }
        Ok(())
    }

    /// Shapes the text of every pending leaf, in parallel, and sets the
    /// results in document order.
    fn shape_pending(&mut self, parallel: Parallel<'_>) -> Result<(), Error> {
        let pending = std::mem::take(&mut self.pending);
        // The leaves, not the tree: box styles cannot be shared
        // between threads.
        let mut jobs = Vec::with_capacity(pending.len());
        let mut order = Vec::new();
        let generated = pending
            .iter()
            .filter(|job| job.reuse == ShapeReuse::GeneratedCell)
            .count();
        let reuse = generated >= SHAPE_SHARE_MIN_JOBS;
        if reuse {
            order.reserve_exact(pending.len());
            let mut scheduled = ShapeShareCache::new(generated);
            for job in &pending {
                let leaf = self.tree.text(job.id);
                let text = job.text.as_ref();
                if job.reuse == ShapeReuse::GeneratedCell
                    && text.len() <= SHAPE_SHARE_MAX_BYTES
                    && let Some(leaf) = leaf
                    && let Some(existing) =
                        scheduled.lookup_or_insert(leaf.shape_style(), text, jobs.len())
                {
                    order.push(existing);
                    continue;
                }
                order.push(jobs.len());
                jobs.push(ShapeJob {
                    leaf,
                    text,
                    ends: job.ends.as_deref(),
                });
            }
        } else {
            jobs.extend(pending.iter().map(|job| ShapeJob {
                leaf: self.tree.text(job.id),
                text: job.text.as_ref(),
                ends: job.ends.as_deref(),
            }));
        }
        let results = shape_all(&jobs, self.text, parallel);
        if reuse {
            self.apply_shapes(
                &pending,
                order.into_iter().map(|index| results[index].clone()),
            )
        } else {
            self.apply_shapes(&pending, results)
        }
    }

    fn apply_shapes(
        &mut self,
        pending: &[PendingText<'_>],
        results: impl IntoIterator<Item = Result<Shaped, Error>>,
    ) -> Result<(), Error> {
        for (job, shaped) in pending.iter().zip(results) {
            let shaped = shaped.map_err(|error| {
                error.at(match job.at {
                    PendingPath::Child { parent, index } => self.tree.child_path(parent, index),
                    PendingPath::Parent(parent) => self.tree.path(parent),
                })
            })?;
            if let Some(leaf) = self.tree.text_mut(job.id) {
                leaf.apply(shaped);
            }
        }
        Ok(())
    }

    /// Shapes every text with placeholders with its estimated values.
    fn estimate_fields(&mut self) -> Result<(), Error> {
        for id in std::mem::take(&mut self.fields) {
            let text = match self.tree.text(id).and_then(|leaf| leaf.fields.as_ref()) {
                Some(field) => {
                    estimate(&self.tree, field).map_err(|error| error.at(self.tree.path(id)))?
                }
                None => continue,
            };
            if let Some(leaf) = self.tree.text_mut(id) {
                leaf.set_resolved(&mut self.typesetter, text)
                    .map_err(|error| error.at(self.tree.path(id)))?;
            }
        }
        Ok(())
    }

    fn children<'s>(
        &mut self,
        parent: BoxId,
        children: &[Node],
        styles: &mut impl Iterator<Item = &'s NodeStyle>,
        lang: Option<&str>,
    ) -> Result<(), Error> {
        let mut ids = Vec::with_capacity(children.len());
        for (index, child) in children.iter().enumerate() {
            let style = styles.next().ok_or_else(|| {
                Error::new(ErrorCode::Internal, "styles and IR nodes are out of step")
            })?;
            let id = match child {
                Node::View(view) => {
                    let id = self.push(
                        style,
                        NodeRole::Container,
                        Some(parent),
                        index,
                        BoxKind::Container,
                    )?;
                    self.markers(id, &view.markers, None);
                    let lang = view.lang.as_deref().or(lang);
                    self.children(id, &view.children, styles, lang)?;
                    id
                }
                Node::Text(text) => {
                    let Some(text_style) = style.text else {
                        return Err(Error::new(
                            ErrorCode::Internal,
                            "text node without text style",
                        )
                        .at(self.tree.child_path(parent, index)));
                    };
                    let lang = text.lang.as_deref().or(lang);
                    let mut leaf = self.text_leaf(text_style, lang);
                    let has_fields = text.text.has_fields();
                    let segments = if let Some(inline) = style.inline {
                        let mut content = InlineContent::new(&leaf);
                        let mut segments = Vec::new();
                        self.inline_parts(
                            &text.text,
                            &mut content,
                            &mut self.pools.inline(inline).iter(),
                            &mut segments,
                            InlineParent {
                                tag: None,
                                paint: 0,
                                link: None,
                                element: None,
                                lang,
                                path: ".text",
                            },
                        )
                        .map_err(|error| error.at(self.tree.child_path(parent, index)))?;
                        if leaf.paragraph.truncation.is_active() {
                            content.add_ellipsis()?;
                        }
                        leaf.inline = Some(Arc::new(content));
                        Some(segments.into_boxed_slice())
                    } else {
                        self.segments(&text.text)
                    };
                    let has_references = segments.as_ref().is_some_and(|segments| {
                        segments
                            .iter()
                            .any(|segment| matches!(segment, Segment::PageReference(..)))
                    });
                    // Texts with placeholders are shaped with estimates once
                    // the tree is built; all others with the pending texts.
                    let initial = if has_fields {
                        leaf.fields = segments.map(|segments| {
                            Box::new(FieldText {
                                segments,
                                template: self.template,
                                inline: leaf.inline.is_some(),
                                current: ResolvedText::default(),
                            })
                        });
                        None
                    } else if let Some(segments) = segments {
                        Some(
                            ResolvedText::inline_literals(&segments, self.tree.max_text_bytes)
                                .map_err(|error| error.at(self.tree.child_path(parent, index)))?,
                        )
                    } else {
                        Some(ResolvedText {
                            text: text.text.literal(),
                            ends: None,
                        })
                    };
                    let leaf_index = self.tree.push_text(leaf)?;
                    let id = self.push(
                        style,
                        NodeRole::Text,
                        Some(parent),
                        index,
                        BoxKind::Text(leaf_index),
                    )?;
                    // The path of an error needs the node's place in the tree.
                    if let Some(initial) = initial {
                        self.pending.push(PendingText {
                            id,
                            text: Cow::Owned(initial.text),
                            ends: initial.ends.map(Vec::into_boxed_slice),
                            reuse: ShapeReuse::Independent,
                            at: PendingPath::Child { parent, index },
                        });
                    }
                    if has_fields {
                        self.fields.push(id);
                        match self.region {
                            Some(region) => {
                                if let Some(region) = self.tree.regions.get_mut(region) {
                                    region.dynamic = true;
                                }
                            }
                            None => {
                                self.tree.body_fields.push(id);
                                self.mark_dynamic(id);
                            }
                        }
                    }
                    if has_references {
                        self.tree.reference_fields.push(id);
                    }
                    self.markers(id, &text.markers, Some(&text.text));
                    id
                }
                Node::Image(image) => {
                    let asset = self.assets.raster(image.asset).ok_or_else(|| {
                        Error::new(ErrorCode::Internal, "image asset was not loaded")
                    })?;
                    let natural = Natural {
                        // At most 2^32 pixels per side; f32 keeps 24
                        // significant bits, more than layout needs.
                        width: asset.width as f32,
                        height: asset.height as f32,
                        fit: ObjectFit::Fill,
                        position: ObjectPosition::CENTER,
                    };
                    self.image_box(parent, index, style, image.asset, &natural, &image.markers)?
                }
                Node::Svg(svg) => {
                    let asset = self.assets.svg(svg.asset).ok_or_else(|| {
                        Error::new(ErrorCode::Internal, "SVG asset was not loaded")
                    })?;
                    let natural = Natural {
                        width: asset.width,
                        height: asset.height,
                        fit: asset.fit,
                        position: asset.position,
                    };
                    self.image_box(parent, index, style, svg.asset, &natural, &svg.markers)?
                }
                Node::Table(table) => self.table(parent, index, table, style, styles, lang)?,
            };
            let node = self.tree.node_mut(id);
            if let Some(nav) = navigation::of(child) {
                node.extras_mut().nav = Some(nav);
            }
            if self.tagged {
                node.extras_mut().tag = Some(Box::new(BoxTag::of(child)));
            }
            ids.push((id, self.pools.computed(style.computed).order.unwrap_or(0)));
        }
        let parent_node = self.tree.node_mut(parent);
        if matches!(parent_node.style.display, Display::Flex | Display::Grid) {
            // `order` changes the order-modified document order of flex and grid items.
            ids.sort_by_key(|&(_, order)| order);
        }
        parent_node.children = ids.into_iter().map(|(id, _)| id).collect();
        Ok(())
    }

    /// The box of image or SVG node `index` of `parent`, showing `asset` at
    /// its `natural` size.
    fn image_box(
        &mut self,
        parent: BoxId,
        index: usize,
        style: &NodeStyle,
        asset: u32,
        natural: &Natural,
        markers: &[MarkerSet],
    ) -> Result<BoxId, Error> {
        let leaf = ImageLeaf::new(asset, natural, self.pools.computed(style.computed));
        let id = self.push(
            style,
            NodeRole::Image,
            Some(parent),
            index,
            BoxKind::Image(Box::new(leaf)),
        )?;
        self.markers(id, markers, None);
        Ok(id)
    }

    fn text_leaf(&mut self, id: TextStyleId, lang: Option<&str>) -> TextLeaf {
        let paragraph = self.prepared_paragraph(id, lang);
        TextLeaf::unshaped_with_prepared(self.fonts, self.pools.text(id), paragraph)
    }

    fn prepared_paragraph(
        &mut self,
        id: TextStyleId,
        lang: Option<&str>,
    ) -> Arc<PreparedParagraph> {
        let language = match lang {
            None => 0,
            Some(lang) => match self.languages.get(lang) {
                Some(&language) => language,
                None => {
                    let language = self.languages.len() + 1;
                    self.languages.insert(lang.into(), language);
                    language
                }
            },
        };
        let text_style = self.pools.text(id);
        let paragraph = self
            .paragraphs
            .entry((id, language))
            .or_insert_with(|| prepare_paragraph(text_style, lang, self.fonts));
        Arc::clone(paragraph)
    }

    fn push(
        &mut self,
        style: &NodeStyle,
        role: NodeRole,
        parent: Option<BoxId>,
        child_index: usize,
        kind: BoxKind,
    ) -> Result<BoxId, Error> {
        let prepared = self.prepare_box(style, role);
        self.push_prepared(&prepared, parent, child_index, kind)
    }

    /// The gradient behind boxes and spans of a computed style, resolved
    /// once for each text color and font size.
    fn gradient(&mut self, id: ComputedId, color: Rgba, font_size: f32) -> Option<Arc<Gradient>> {
        let pools = self.pools;
        let style = pools.computed(id).gradient.as_deref()?;
        let key = [color.r, color.g, color.b, color.a, font_size].map(f32::to_bits);
        self.gradients
            .entry((id, key))
            .or_insert_with(|| style.resolve(color, font_size).map(Arc::new))
            .clone()
    }

    fn prepare_box(&mut self, style: &NodeStyle, role: NodeRole) -> PreparedBox {
        let box_style = self.box_style(style, role);
        let computed = self.pools.computed(style.computed);
        let relative = (computed.position == Some(Position::Relative)).then(|| {
            let inset = &computed.inset;
            [inset.top, inset.right, inset.bottom, inset.left]
                .map(|side| side.unwrap_or(LengthOrAuto::Auto))
        });
        let decoration = if matches!(role, NodeRole::Root { .. }) {
            // The page background repeats on every page; the template paints it.
            None
        } else {
            let color = self.pools.color(style.color);
            let gradient = self.gradient(style.computed, color, style.font_size);
            Some(Decoration::new(
                computed,
                color,
                style.font_size,
                &box_style,
                gradient,
            ))
            .filter(Decoration::is_needed)
            .map(Rc::new)
        };
        PreparedBox {
            style: box_style,
            breaks: Breaks::from_style(style, computed),
            decoration,
            font_size: style.font_size,
            relative,
        }
    }

    fn push_prepared(
        &mut self,
        prepared: &PreparedBox,
        parent: Option<BoxId>,
        child_index: usize,
        kind: BoxKind,
    ) -> Result<BoxId, Error> {
        let id = BoxId::from_index(self.tree.nodes.len());
        // Keep the saturated encoding out of the arena.
        if id.0 == NonZeroU32::MAX {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                "too many layout boxes",
            ));
        }
        self.tree.nodes.push(BoxNode {
            style: Rc::clone(&prepared.style),
            kind,
            children: BoxChildren::Empty,
            parent,
            child_index: u32::try_from(child_index).unwrap_or(u32::MAX),
            content_offset: 0.0,
            breaks: prepared.breaks,
            decoration: prepared.decoration.clone(),
            font_size: prepared.font_size,
            layout: Layout::default(),
            flow: Flow::default(),
            dynamic: false,
            holds_ratio: false,
            extras: prepared.relative.map(|relative| {
                Box::new(BoxExtras {
                    relative: Some(Box::new(relative)),
                    ..BoxExtras::default()
                })
            }),
        });
        if prepared.style.aspect_ratio.is_some() {
            self.mark_ratio(id);
        }
        Ok(id)
    }

    /// The layout style of a box, shared with every earlier box converted
    /// from the same inputs. Conversion is a pure function of them; a
    /// `calc()` length gets one entry in the calc table for all boxes that
    /// share the style, with the same value. Page roots are converted for
    /// themselves: their style carries the page size and is changed later.
    fn box_style(&mut self, style: &NodeStyle, role: NodeRole) -> Rc<BoxStyle> {
        let input = StyleInput {
            style: self.pools.computed(style.computed),
            font_size: style.font_size,
            role,
            direction: style.direction,
        };
        let role_key = match role {
            NodeRole::Root { .. } => return Rc::new(convert(&input)),
            NodeRole::Container => 0,
            NodeRole::Text => 1,
            NodeRole::Image => 2,
            NodeRole::TablePart => 3,
            NodeRole::Table => 4,
        };
        let key = StyleKey {
            computed: style.computed,
            font_size: style.font_size.to_bits(),
            role: role_key,
            direction: style.direction,
        };
        if let Some(shared) = self.box_styles.get(&key) {
            return Rc::clone(shared);
        }
        let converted = Rc::new(convert(&input));
        self.tree.has_content_sizes |=
            converted.aspect_ratio.is_some() || converted.has_content_limits();
        self.box_styles.insert(key, Rc::clone(&converted));
        converted
    }
}
