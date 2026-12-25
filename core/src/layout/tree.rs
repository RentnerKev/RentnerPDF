//! The box tree: one node per page and content node of the IR, in an index
//! arena (D-11) built in document pre-order, so a parent's id is always
//! smaller than its children's.

mod content;
mod node;
mod sharing;
mod table;

use std::borrow::Cow;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use node::BoxExtras;
pub(super) use node::{BoxChildren, BoxKind, BoxNode, Breaks, PageTemplate};
pub(crate) use node::{BoxId, Break};
use sharing::ShapeReuse;

use super::box_style::{BoxStyle, Display, NodeRole, StyleInput, convert};
use super::fields::{FieldText, ResolvedText, Segment};
use super::flow::Flow;
use super::geometry::Layout;
use super::image::{ImageLeaf, Natural};
use super::inline::InlineContent;
use super::paint_style::{Decoration, fill};
use super::sizing::LayoutCaches;
use super::structure::BoxTag;
use super::template::{Numbering, Region, Slots, TemplateLetterhead, Variants};
use super::text::{PreparedParagraph, TextLeaf};
use crate::assets::Assets;
use crate::error::{Error, ErrorCode};
use crate::hash::FxHashMap;
use crate::ir::{Document, Letterhead, MarkerSet, Node, PageNumberFormat, RegionKind, VariantKind};
use crate::navigation;
use crate::parallel::Parallel;
use crate::style::{
    ComputedId, Direction, DocumentStyles, Gradient, LengthOrAuto, NodeStyle, ObjectFit,
    ObjectPosition, PageStyle, Position, Rgba, StylePools, TextStyleId,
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
