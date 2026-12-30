//! The box tree: one node per page and content node of the IR, in an index
//! arena (D-11) built in document pre-order, so a parent's id is always
//! smaller than its children's.

mod boxes;
mod content;
mod lists;
mod node;
mod notes;
mod page;
mod sharing;
mod table;

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;

use lists::ListMarks;
pub(super) use lists::{ListMark, MarkPlace, MarkShape};
pub(super) use node::{BoxChildren, BoxKind, BoxNode, Breaks, PageTemplate};
pub(crate) use node::{BoxId, Break};
use notes::Notes;
use sharing::ShapeReuse;

use super::box_style::{BoxStyle, NodeRole};
use super::paint_style::Decoration;
use super::sizing::LayoutCaches;
use super::template::{Region, TemplateLetterhead};
use super::text::{PreparedParagraph, TextLeaf};
use crate::assets::Assets;
use crate::error::{Error, ErrorCode};
use crate::hash::FxHashMap;
use crate::ir::Document;
use crate::parallel::Parallel;
use crate::style::{
    ColorId, ComputedId, Direction, DocumentStyles, Gradient, LengthOrAuto, StylePools, TextStyleId,
};
use crate::text::{FontRegistry, TextContext, Typesetter};

const _: () = assert!(std::mem::size_of::<BoxChildren>() <= std::mem::size_of::<Vec<BoxId>>());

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
    /// The markers of list items.
    pub(super) list_marks: ListMarks,
    pub(super) notes: Notes,
    /// Whether the content sets markers or has texts with placeholders.
    pub(super) has_dynamic_content: bool,
    /// The measurement cache of every box, by box index, while the
    /// layout passes run (`BoxTree::create_caches`, `BoxTree::drop_caches`);
    /// a box without one is measured anew.
    pub(super) caches: LayoutCaches,
    /// Whether any box has a size that takes measuring its content once
    /// more (an aspect ratio, `min-h-fit`).
    pub(super) has_content_sizes: bool,
    /// Whether any box has a transform.
    pub(super) has_transforms: bool,
    /// Whether any box has an opacity below 1.
    pub(super) has_opacities: bool,
    /// Whether any box aligns itself or its children at their baselines.
    pub(super) has_baselines: bool,
    /// Whether painting records where the elements with an `id` or `data-*`
    /// attributes are. Only a live preview needs it.
    pub(super) records_elements: bool,
    /// Whether painting draws the frames of all boxes over the pages.
    pub(super) shows_frames: bool,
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
                list_marks: ListMarks::default(),
                notes: Notes::default(),
                has_dynamic_content: false,
                caches: LayoutCaches::default(),
                has_content_sizes: false,
                has_transforms: false,
                has_opacities: false,
                has_baselines: false,
                records_elements: false,
                shows_frames: document.shows_layout(),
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
            prepared: FxHashMap::default(),
            languages: FxHashMap::default(),
            paragraphs: FxHashMap::default(),
            gradients: FxHashMap::default(),
            mark_texts: FxHashMap::default(),
        };
        for (index, (page, page_style)) in document.pages.iter().zip(&styles.pages).enumerate() {
            builder.page(index, page, page_style, document.meta.lang.as_deref())?;
        }
        builder.shape_pending(parallel)?;
        builder.estimate_fields()?;
        builder.place_list_marks();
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

    /// Whether box `id` or something in it can be seen: not if it is hidden,
    /// and not if it is invisible with all of its content.
    pub(super) fn shows_anything(&self, id: BoxId) -> bool {
        let node = self.node(id);
        if node.is_hidden() || node.visible {
            return !node.is_hidden();
        }
        let has_visible_span = self
            .text(id)
            .and_then(|leaf| leaf.inline.as_ref())
            .is_some_and(|inline| inline.is_shown());
        has_visible_span
            || node
                .children
                .iter()
                .any(|&child| self.shows_anything(child))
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
    /// Whether boxes get the [`BoxTag`](super::structure::BoxTag)s of their nodes.
    pub(super) tagged: bool,
    /// Converted layout styles by their document-local inputs.
    box_styles: FxHashMap<StyleKey, Rc<BoxStyle>>,
    /// What boxes with the same style and role share.
    prepared: FxHashMap<PreparedKey, Rc<PreparedBox>>,
    /// Effective languages are interned once to keep paragraph lookups allocation-free.
    languages: FxHashMap<Box<str>, usize>,
    paragraphs: FxHashMap<(TextStyleId, usize), Arc<PreparedParagraph>>,
    gradients: FxHashMap<GradientKey, Option<Arc<Gradient>>>,
    /// The texts of list markers by their style and text.
    mark_texts: FxHashMap<(*const PreparedParagraph, Box<str>), Rc<TextLeaf>>,
}

/// What a gradient depends on besides the box: the computed style, the text
/// color and the font size.
type GradientKey = (ComputedId, [u32; 5]);

/// What a box takes from its style and role, reused across repeated boxes.
struct PreparedBox {
    style: Rc<BoxStyle>,
    breaks: Breaks,
    decoration: Option<Rc<Decoration>>,
    font_size: f32,
    visible: bool,
    relative: Option<[LengthOrAuto; 4]>,
}

/// The inputs of a [`PreparedBox`]: those of its style and the inherited
/// values it holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct PreparedKey {
    style: StyleKey,
    color: ColorId,
    widows: u16,
    orphans: u16,
    in_column: bool,
    visible: bool,
}

/// The inputs of [`convert`](super::box_style::convert) besides page roots'
/// sizes: the computed style ID, the font size that em resolves against, the
/// role, the direction, and whether the box may have columns.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct StyleKey {
    computed: ComputedId,
    font_size: u32,
    role: u8,
    direction: Direction,
    may_have_columns: bool,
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

#[derive(Clone, Copy)]
enum PendingPath {
    /// Child `index` of `parent`: a text node.
    Child { parent: BoxId, index: usize },
    /// The parent's path: a generated text such as a table cell's value.
    Parent(BoxId),
}
