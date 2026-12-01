//! The box tree: one node per page and content node of the IR, in an index
//! arena (D-11) built in document pre-order, so a parent's id is always
//! smaller than its children's.

use taffy::NodeId;

use super::flow::Flow;
use super::image::{ImageLeaf, Natural};
use super::paint_style::{Decoration, fill};
use super::table::TableBox;
use super::taffy_style::{CalcTable, NodeRole, StyleInput, convert};
use super::text::TextLeaf;
use crate::assets::Assets;
use crate::display::Fill;
use crate::error::{Error, ErrorCode};
use crate::ir::{Document, Node};
use crate::navigation::{self, Navigation};
use crate::style::{
    BreakBetween, BreakInside, DocumentStyles, LengthOrAuto, NodeStyle, ObjectFit, ObjectPosition,
    PageStyle, Position,
};
use crate::text::{FontRegistry, Typesetter};

/// Index of a node in the [`BoxTree`] arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BoxId(u32);

impl BoxId {
    pub(super) fn index(self) -> usize {
        self.0 as usize
    }

    pub(super) fn from_index(index: usize) -> Self {
        Self(u32::try_from(index).unwrap_or(u32::MAX))
    }

    pub(super) fn from_node(node: NodeId) -> Self {
        // Every NodeId the layout algorithms see was created from a BoxId.
        Self(u32::try_from(usize::from(node)).unwrap_or(u32::MAX))
    }
}

impl From<BoxId> for NodeId {
    fn from(id: BoxId) -> Self {
        NodeId::from(id.index())
    }
}

/// A break opportunity's rule between two siblings (CSS `break-before` /
/// `break-after`), reduced to what paged media needs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Break {
    #[default]
    Auto,
    Avoid,
    Page,
}

impl Break {
    fn from_style(value: Option<BreakBetween>) -> Self {
        match value {
            None | Some(BreakBetween::Auto | BreakBetween::Column) => Self::Auto,
            Some(BreakBetween::Avoid | BreakBetween::AvoidPage) => Self::Avoid,
            // Without facing pages, `left`, `right` and `all` force a plain page break.
            Some(
                BreakBetween::Page | BreakBetween::Left | BreakBetween::Right | BreakBetween::All,
            ) => Self::Page,
        }
    }

    /// The stronger of two rules at the same break opportunity: a forced
    /// break wins over `avoid`, which wins over `auto`.
    pub(super) fn max(self, other: Self) -> Self {
        Ord::max(self, other)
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
    fn from_style(style: &NodeStyle) -> Self {
        Self {
            before: Break::from_style(style.computed.break_before),
            after: Break::from_style(style.computed.break_after),
            avoid_inside: matches!(
                style.computed.break_inside,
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
    /// A text node: a block box holding one paragraph.
    Text(Box<TextLeaf>),
    /// An image node: an atomic replaced box.
    Image(Box<ImageLeaf>),
    /// A table node: its children are its rows in visual order, laid out
    /// by the table algorithm (`layout/table`).
    Table(Box<TableBox>),
}

pub(super) struct BoxNode {
    /// Taffy's input for this node; lengths are resolved to points, `%`
    /// and `calc()` stay relative.
    pub(super) style: taffy::Style,
    pub(super) kind: BoxKind,
    /// Children in layout order: document order, sorted by `order` in flex
    /// and grid containers. Absolutely positioned and `display: none`
    /// children are included; Taffy skips them.
    pub(super) children: Vec<BoxId>,
    pub(super) parent: Option<BoxId>,
    /// Position among the IR parent's children (the page index for roots),
    /// for IR paths in errors and diagnostics.
    pub(super) child_index: u32,
    /// Set for boxes the engine generates instead of an IR node: the path
    /// suffix after the parent's path (`.value`, `.runningTotals`).
    pub(super) generated: Option<&'static str>,
    /// Vertical offset of the in-flow children when painting: the free
    /// space above a table cell's content (`vertical-align`).
    pub(super) content_offset: f32,
    pub(super) breaks: Breaks,
    pub(super) decoration: Decoration,
    /// `position: relative` insets, applied when painting.
    pub(super) relative: Option<[LengthOrAuto; 4]>,
    pub(super) font_size: f32,
    pub(super) cache: taffy::Cache,
    /// Unrounded layout from Taffy, relative to the parent's border box
    /// (relative to the containing block for absolutely positioned boxes).
    pub(super) layout: taffy::Layout,
    /// Absolutely positioned boxes whose containing block this node is.
    pub(super) hoisted: Vec<NodeId>,
    /// How pagination treats the box; set after sizing.
    pub(super) flow: Flow,
    /// Anchor, link and outline entry of the box, if it has any.
    pub(super) nav: Option<Box<Navigation>>,
}

impl BoxNode {
    pub(super) fn is_out_of_flow(&self) -> bool {
        self.style.position == taffy::Position::Absolute
    }

    pub(super) fn is_hidden(&self) -> bool {
        self.style.display == taffy::Display::None
    }

    pub(super) fn text(&self) -> Option<&TextLeaf> {
        match &self.kind {
            BoxKind::Text(leaf) => Some(leaf),
            BoxKind::Container | BoxKind::Image(_) | BoxKind::Table(_) => None,
        }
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
    pub(super) width: f32,
    pub(super) height: f32,
    /// Top and bottom of the content area on every page of the template.
    pub(super) content_top: f32,
    pub(super) content_bottom: f32,
    pub(super) background: Option<Fill>,
    /// A PDF page drawn behind the content of every page.
    pub(super) letterhead: Option<TemplateLetterhead>,
}

/// A letterhead page with its size in points.
pub(super) struct TemplateLetterhead {
    pub(super) asset: u32,
    pub(super) page: u32,
    pub(super) width: f32,
    pub(super) height: f32,
    /// IR path of the page's letterhead.
    pub(super) path: String,
}

pub(super) struct BoxTree {
    pub(super) nodes: Vec<BoxNode>,
    pub(super) templates: Vec<PageTemplate>,
    pub(super) calc: CalcTable,
}

impl BoxTree {
    /// Builds the tree for `document`, shapes every text node and sizes
    /// image nodes from their headers in `images`.
    pub(super) fn build(
        document: &Document,
        styles: &DocumentStyles,
        fonts: &FontRegistry,
        assets: &Assets,
    ) -> Result<Self, Error> {
        let mut builder = Builder {
            tree: Self {
                nodes: Vec::new(),
                templates: Vec::with_capacity(document.pages.len()),
                calc: CalcTable::default(),
            },
            typesetter: Typesetter::new(fonts),
            fonts,
            assets,
        };
        for (index, (page, page_style)) in document.pages.iter().zip(&styles.pages).enumerate() {
            builder.page(index, page, page_style, document.meta.lang.as_deref())?;
        }
        Ok(builder.tree)
    }

    pub(super) fn node(&self, id: BoxId) -> &BoxNode {
        &self.nodes[id.index()]
    }

    pub(super) fn node_mut(&mut self, id: BoxId) -> &mut BoxNode {
        &mut self.nodes[id.index()]
    }

    /// The IR path of a node, for example `pages[0].children[2].children[1]`.
    /// Generated boxes and their descendants get the path of the IR node
    /// they come from with a suffix, for example `….runningTotals`.
    pub(super) fn path(&self, id: BoxId) -> String {
        let mut indices = Vec::new();
        let mut suffix = None;
        let mut current = id;
        loop {
            let node = self.node(current);
            if let Some(generated) = node.generated {
                indices.clear();
                suffix = Some(generated);
            } else {
                indices.push(node.child_index);
            }
            match node.parent {
                Some(parent) => current = parent,
                None => break,
            }
        }
        let mut indices = indices.into_iter().rev();
        let mut path = format!("pages[{}]", indices.next().unwrap_or(0));
        for index in indices {
            path.push_str(&format!(".children[{index}]"));
        }
        if let Some(suffix) = suffix {
            path.push_str(suffix);
        }
        path
    }
}

mod table;

struct Builder<'a> {
    tree: BoxTree,
    typesetter: Typesetter<'a>,
    fonts: &'a FontRegistry,
    assets: &'a Assets,
}

impl Builder<'_> {
    fn page(
        &mut self,
        index: usize,
        page: &crate::ir::Page,
        style: &PageStyle,
        lang: Option<&str>,
    ) -> Result<(), Error> {
        let (width, height) = page.dimensions();
        let content_top = style.padding.top;
        let content_bottom = height - style.padding.bottom;
        let role = NodeRole::Root {
            width,
            padding_left: style.padding.left,
            padding_right: style.padding.right,
            min_height: (content_bottom - content_top).max(0.0),
        };
        let root = self.push(&style.node, role, None, index, BoxKind::Container)?;
        let letterhead = page.letterhead.as_ref().and_then(|letterhead| {
            let page = letterhead.page.unwrap_or(0);
            let pdf = self.assets.pdf(letterhead.asset)?;
            let &(width, height) = pdf.pages.get(usize::try_from(page).ok()?)?;
            Some(TemplateLetterhead {
                asset: letterhead.asset,
                page,
                width,
                height,
                path: format!("pages[{index}].letterhead"),
            })
        });
        self.tree.templates.push(PageTemplate {
            root,
            width,
            height,
            content_top,
            content_bottom,
            background: style.background.map(fill),
            letterhead,
        });
        let mut styles = style.nodes.iter();
        self.children(root, &page.children, &mut styles, lang)?;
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
                    let lang = view.lang.as_deref().or(lang);
                    self.children(id, &view.children, styles, lang)?;
                    id
                }
                Node::Text(text) => {
                    let leaf = match &style.text {
                        Some(text_style) => TextLeaf::new(
                            &mut self.typesetter,
                            self.fonts,
                            &text.text,
                            text_style,
                            text.lang.as_deref().or(lang),
                        ),
                        None => Err(Error::new(
                            ErrorCode::Internal,
                            "text node without text style",
                        )),
                    };
                    let leaf = match leaf {
                        Ok(leaf) => leaf,
                        Err(error) => {
                            // The path needs the node's place in the tree.
                            let path = format!("{}.children[{index}]", self.tree.path(parent));
                            return Err(error.at(path));
                        }
                    };
                    self.push(
                        style,
                        NodeRole::Text,
                        Some(parent),
                        index,
                        BoxKind::Text(Box::new(leaf)),
                    )?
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
                    let leaf = ImageLeaf::new(image.asset, &natural, &style.computed);
                    self.push(
                        style,
                        NodeRole::Image,
                        Some(parent),
                        index,
                        BoxKind::Image(Box::new(leaf)),
                    )?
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
                    let leaf = ImageLeaf::new(svg.asset, &natural, &style.computed);
                    self.push(
                        style,
                        NodeRole::Image,
                        Some(parent),
                        index,
                        BoxKind::Image(Box::new(leaf)),
                    )?
                }
                Node::Table(table) => self.table(parent, index, table, style, styles, lang)?,
            };
            self.tree.node_mut(id).nav = navigation::of(child);
            ids.push((id, style.computed.order.unwrap_or(0)));
        }
        let parent_node = self.tree.node_mut(parent);
        if matches!(
            parent_node.style.display,
            taffy::Display::Flex | taffy::Display::Grid
        ) {
            // `order` changes the order-modified document order of flex and grid items.
            ids.sort_by_key(|&(_, order)| order);
        }
        parent_node.children = ids.into_iter().map(|(id, _)| id).collect();
        Ok(())
    }

    fn push(
        &mut self,
        style: &NodeStyle,
        role: NodeRole,
        parent: Option<BoxId>,
        child_index: usize,
        kind: BoxKind,
    ) -> Result<BoxId, Error> {
        let id = u32::try_from(self.tree.nodes.len())
            .map(BoxId)
            .map_err(|_| Error::new(ErrorCode::LimitExceeded, "too many layout boxes"))?;
        let taffy_style = convert(
            &StyleInput {
                style: &style.computed,
                font_size: style.font_size,
                role,
            },
            &mut self.tree.calc,
        );
        let relative = (style.computed.position == Some(Position::Relative)).then(|| {
            let inset = &style.computed.inset;
            [inset.top, inset.right, inset.bottom, inset.left]
                .map(|side| side.unwrap_or(LengthOrAuto::Auto))
        });
        let decoration = if matches!(role, NodeRole::Root { .. }) {
            // The page background repeats on every page; the template paints it.
            Decoration::default()
        } else {
            Decoration::new(style, &taffy_style)
        };
        self.tree.nodes.push(BoxNode {
            style: taffy_style,
            kind,
            children: Vec::new(),
            parent,
            child_index: u32::try_from(child_index).unwrap_or(u32::MAX),
            generated: None,
            content_offset: 0.0,
            breaks: Breaks::from_style(style),
            decoration,
            relative,
            font_size: style.font_size,
            cache: taffy::Cache::new(),
            layout: taffy::Layout::with_order(0),
            hoisted: Vec::new(),
            flow: Flow::default(),
            nav: None,
        });
        Ok(id)
    }
}
