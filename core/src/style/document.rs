//! Styling a whole IR document: each node's class list and typed `style`
//! through the cascade, inheritance from page to view to text, and warnings
//! with IR paths. `strict` turns `UNKNOWN_CLASS`, `INVALID_VALUE` and
//! `UNSUPPORTED_CLASS` into errors.
//!
//! Layout reads the computed style of every node (box, flex, grid and paging
//! properties), the inherited font size and color that resolve `em` lengths
//! and `currentColor`, and the inherited text properties, which feed the text
//! pipeline's [`ParagraphStyle`].

mod field;
mod inherited;
mod inline_text;
mod list;
mod pools;
mod table;

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::sync::Arc;

pub(crate) use inherited::ColumnRole;
use inherited::{
    DEFAULT_ORPHANS, DEFAULT_WIDOWS, Inherited, InheritedLineHeight, NodeDirection,
    ROOT_LINE_HEIGHT, TextSizes, auto_direction, table_auto_direction,
};
pub(crate) use pools::{ColorId, ComputedId, ListMarkerId, NodeStyle, StylePools, TextStyleId};
use pools::{StyleBuilder, UNSTYLED};
pub(crate) use table::{ColumnWidth, TableStyle};

use super::color::Rgba;
use super::computed::{Cascade, Origin};
use super::decl::{
    Direction, FontStyle as SpecifiedFontStyle, Hyphens as SpecifiedHyphens, TextTransform,
    TextWrapStyle as SpecifiedTextWrapStyle,
};
use super::list::ListMarker;
use super::text_decoration::TextDecorations;
use super::units::Length;
use super::variant::NodeContext;
use super::{ClassList, StyleSystem, inline};
use crate::error::Error;
use crate::ir::{
    Document, FontSynthesis, ImageNode, Node, OverflowWrap, Style, SvgNode, TextContent, TextPart,
    WordBreak,
};
use crate::text::{
    HYPHENATION_LANGUAGES, MAX_FONT_SIZE, NumericVariants, ParagraphStyle, TextIndent,
    TextWrapMode, Truncation, WhiteSpaceCollapse, first_strong_direction, hyphenation_patterns,
};
use crate::warning::{Warning, WarningCode};

/// Large documents can provide unique class lists on many individual nodes.
const MAX_RENDER_CLASS_LISTS: usize = 4_096;

/// What layout needs from styling, per page in document order.
pub(crate) struct DocumentStyles {
    pub(crate) pages: Vec<PageStyle>,
    pub(crate) pools: StylePools,
    /// Number of box styles, including generated rows represented by templates.
    pub(crate) box_count: usize,
}

pub(crate) struct PageStyle {
    /// Page padding (the page margins) in points.
    pub(crate) padding: Sides,
    pub(crate) background: Option<Rgba>,
    /// The page box: display, gaps and alignment for its children.
    pub(crate) node: NodeStyle,
    /// Styles of the page's content nodes in document order (pre-order:
    /// a view, then its subtree, then its next sibling).
    pub(crate) nodes: Vec<NodeStyle>,
    /// Styles of the headers and footers in the order of
    /// [`Page::regions`](crate::ir::Page): each region's implicit root (the
    /// page's inherited values without classes) and its nodes in pre-order.
    pub(crate) regions: Vec<RegionStyle>,
}

/// The styles of one header or footer.
pub(crate) struct RegionStyle {
    pub(crate) root: NodeStyle,
    pub(crate) nodes: Vec<NodeStyle>,
}

/// Resolved lengths per side, in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Sides {
    pub(crate) top: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
    pub(crate) left: f32,
}

/// The line height of a text node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum LineHeight {
    /// `normal`: from the font's metrics.
    Normal,
    Points(f32),
}

/// Inherited text properties of one text node. `paragraph` carries the
/// family, weight, slant, size, alignment and letter spacing; layout adds
/// the line width and language, resolves `line_height` and applies
/// `text_transform` to the text before shaping.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextStyle {
    pub(crate) paragraph: ParagraphStyle,
    pub(crate) line_height: LineHeight,
    pub(crate) color: Rgba,
    pub(crate) text_transform: TextTransform,
    pub(crate) decorations: TextDecorations,
    pub(crate) truncation: Truncation,
}

/// A span's resolved style, in the preorder of the text node's inline spans.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct StyledInline {
    pub(crate) computed: ComputedId,
    pub(crate) text: TextStyleId,
    pub(crate) background: Option<Rgba>,
    pub(crate) opacity: f32,
    pub(crate) visible: bool,
}

/// Styles every page and content node of `document`.
///
/// # Errors
///
/// In `strict` mode, the first `UNKNOWN_CLASS`, `INVALID_VALUE` or
/// `UNSUPPORTED_CLASS` problem as an [`ErrorCode::UnsupportedClass`] error.
pub(crate) fn style_document(
    document: &Document,
    system: &StyleSystem,
    strict: bool,
) -> Result<(DocumentStyles, Vec<Warning>), Error> {
    let mut styler = Styler {
        system,
        strict,
        warnings: Vec::new(),
        reported: HashSet::new(),
        class_lists: HashMap::new(),
        styles: StyleBuilder::new(),
        lists: Vec::new(),
        in_hidden: false,
        marked_items: 0,
        generated_boxes: 0,
    };
    let mut root = Inherited {
        cached_text_style: Cell::new(None),
        font_family: None,
        font_weight: 400,
        font_style: SpecifiedFontStyle::Normal,
        font_synthesis: FontSynthesis::None,
        font_stretch: 100.0,
        font_variations: None,
        dir: NodeDirection {
            direction: None,
            auto: false,
        },
        font_size: system.theme().units().root_font_size_pt,
        line_height: InheritedLineHeight::Multiplier(ROOT_LINE_HEIGHT),
        text_align: None,
        color: Rgba::BLACK,
        letter_spacing: 0.0,
        letter_spacing_percent: 0.0,
        text_indent: TextIndent::default(),
        text_transform: TextTransform::None,
        white_space_collapse: WhiteSpaceCollapse::default(),
        text_wrap_mode: TextWrapMode::default(),
        word_break: WordBreak::default(),
        overflow_wrap: OverflowWrap::default(),
        hyphens: SpecifiedHyphens::Manual,
        text_wrap_style: SpecifiedTextWrapStyle::Auto,
        widows: DEFAULT_WIDOWS,
        orphans: DEFAULT_ORPHANS,
        numeric: NumericVariants::default(),
        decorations: TextDecorations::default(),
        underline_offset: None,
        visible: true,
        truncation: Truncation::default(),
        list: None,
        columns: ColumnRole::Outside,
        lang: document.meta.lang.as_deref().map(Arc::from),
    };
    // The document's `dir` is the direction of every page.
    let direction = root.resolve_dir(document.meta.dir, || {
        document
            .pages
            .iter()
            .find_map(|page| auto_direction(&page.children))
    });
    root.dir.direction = direction.direction;
    let count = document.pages.len();
    let mut pages = Vec::with_capacity(count);
    for (index, page) in document.pages.iter().enumerate() {
        let path = &format_args!("pages[{index}]");
        let context = NodeContext::new(index, count, root.layout_direction());
        let style = styler.node(
            page.class_name.as_deref(),
            page.style.as_deref(),
            &context,
            &root,
            path,
        )?;
        styler.check_background(style, page.background.is_some(), path)?;
        let computed = styler.styles.pools.computed(style);
        let inherited = root.child_with(computed, None, None, None);
        let (width, _) = page.dimensions();
        // Percentages refer to the page width, `em` to the page's font size.
        let side = |length: Option<Length>| {
            length.map_or(0.0, |length| {
                let points = length.resolve(width, inherited.font_size);
                if points.is_finite() {
                    points.max(0.0)
                } else {
                    0.0
                }
            })
        };
        let padding = Sides {
            top: side(computed.padding.top),
            right: side(computed.padding.right),
            bottom: side(computed.padding.bottom),
            left: side(computed.padding.left),
        };
        let background = computed
            .background_color
            .map(|color| color.resolve(inherited.color))
            .filter(|color| color.a > 0.0);
        let mut nodes = Vec::new();
        styler.children(&page.children, path, &inherited, style, &mut nodes)?;
        let mut regions = Vec::new();
        // Headers and footers are not in the columns of the page.
        let mut around_regions = Cow::Borrowed(inherited.as_ref());
        if inherited.columns != ColumnRole::Outside {
            around_regions.to_mut().columns = ColumnRole::Outside;
        }
        for (slot, node) in page.regions() {
            let mut region_nodes = Vec::new();
            let context = NodeContext::new(0, 1, inherited.layout_direction());
            styler.node_styles(
                node,
                &slot.display_path(index),
                &context,
                &around_regions,
                &mut region_nodes,
            )?;
            regions.push(RegionStyle {
                root: styler.styles.node(&around_regions, UNSTYLED, false)?,
                nodes: region_nodes,
            });
        }
        pages.push(PageStyle {
            padding,
            background,
            node: styler.styles.node(&inherited, style, false)?,
            nodes,
            regions,
        });
    }
    let box_count = pages.iter().fold(styler.generated_boxes, |count, page| {
        let region_boxes: usize = page
            .regions
            .iter()
            .map(|region| 1 + region.nodes.len())
            .sum();
        count + 1 + page.nodes.len() + region_boxes
    });
    let styles = DocumentStyles {
        pages,
        pools: styler.styles.pools,
        box_count,
    };
    Ok((styles, styler.warnings))
}

struct LocalClassEntry {
    list: Arc<ClassList>,
    computed: Box<[Option<ComputedId>]>,
    /// The styles below parents with `space-*` or `divide-*`: per style of
    /// the parent, index of the context and direction.
    between: HashMap<(ComputedId, usize, Direction), ComputedId>,
}

impl LocalClassEntry {
    fn resolve(
        &mut self,
        context: &NodeContext,
        styles: &mut StyleBuilder,
    ) -> Result<ComputedId, Error> {
        if let Some(parent) = context.between {
            return self.resolve_child(parent, context, styles);
        }
        let index = self.list.context_index(context);
        let cell = &mut self.computed[index];
        if let Some(id) = *cell {
            return Ok(id);
        }
        let id = styles.add_computed(self.list.resolve_at(context, index))?;
        *cell = Some(id);
        Ok(id)
    }

    /// The style of a child on which `parent` sets space or lines.
    fn resolve_child(
        &mut self,
        parent: ComputedId,
        context: &NodeContext,
        styles: &mut StyleBuilder,
    ) -> Result<ComputedId, Error> {
        let key = (parent, self.list.context_index(context), context.direction);
        if let Some(&id) = self.between.get(&key) {
            return Ok(id);
        }
        let between = styles.pools.computed(parent).between.as_deref();
        let computed = self.list.compute_child(between, context, &[]);
        let id = styles.add_computed(Arc::new(computed))?;
        self.between.insert(key, id);
        Ok(id)
    }
}

/// Nodes whose children take less from `space-*` and `divide-*` than those
/// of a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BetweenUse {
    /// Without children, such as an image.
    NoChildren,
    /// The inline runs of a text.
    InlineText,
    /// Rows and cells have borders but no margins.
    TableParts,
}

impl BetweenUse {
    /// For a text with the content `text`.
    fn of_text(text: &TextContent) -> Self {
        let is_span = |part: &&TextPart| matches!(part, TextPart::Span(_));
        match text {
            TextContent::Parts(parts) if parts.iter().filter(is_span).count() > 1 => {
                Self::InlineText
            }
            _ => Self::NoChildren,
        }
    }
}

struct Styler<'s> {
    system: &'s StyleSystem,
    strict: bool,
    warnings: Vec<Warning>,
    /// Reported problems, so a class repeated on 10,000 rows warns once.
    reported: HashSet<(WarningCode, String, String)>,
    /// An entry exists only after its class issues have been reported once.
    class_lists: HashMap<Box<str>, LocalClassEntry>,
    styles: StyleBuilder,
    /// The number of the next item of every list around the node.
    lists: Vec<i64>,
    /// Whether the node is in a hidden one.
    in_hidden: bool,
    /// How many items took a marker so far, or would if they were shown.
    marked_items: usize,
    generated_boxes: usize,
}

impl Styler<'_> {
    fn children(
        &mut self,
        children: &[Node],
        parent_path: &dyn Display,
        parent: &Inherited,
        parent_style: ComputedId,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let count = children.len();
        let between = self.between(parent_style);
        self.inside(parent_style, |styler| {
            children.iter().enumerate().try_for_each(|(index, child)| {
                let path = &format_args!("{parent_path}.children[{index}]");
                let context = NodeContext::new(index, count, parent.layout_direction())
                    .with_between(between, index + 1 == count);
                styler.node_styles(child, path, &context, parent, nodes)
            })
        })
    }

    /// The style `parent` if it puts space or lines between its children.
    fn between(&self, parent: ComputedId) -> Option<ComputedId> {
        let computed = self.styles.pools.computed(parent);
        computed.between.is_some().then_some(parent)
    }

    /// Styles `node` at `path` and its subtree, in pre-order. A node's own
    /// `dir` applies to its variants and logical sides.
    fn node_styles(
        &mut self,
        child: &Node,
        path: &dyn Display,
        context: &NodeContext,
        parent: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        match child {
            Node::View(view) => {
                let direction = parent.resolve_dir(view.dir, || auto_direction(&view.children));
                let context = context.with_direction(direction.layout());
                let mut style = self.node(
                    view.class_name.as_deref(),
                    view.style.as_deref(),
                    &context,
                    parent,
                    path,
                )?;
                if let Some(field) = view.field.as_deref() {
                    let own = self.styles.pools.computed(style);
                    let computed = field::with_defaults(own, field, direction.layout());
                    style = self.styles.add_computed(Arc::new(computed))?;
                    if let Some(message) = field::without_effect(field) {
                        self.report(Warning::new(WarningCode::NoEffect, message), "rows", path)?;
                    }
                }
                self.check_background(style, view.background.is_some(), path)?;
                let inherited = parent.child_with(
                    self.styles.pools.computed(style),
                    Some(direction),
                    view.lang.as_deref(),
                    None,
                );
                let role = view.role.as_deref();
                let marked = self.marked_items;
                let mut node = self.styles.node(&inherited, style, view.field.is_some())?;
                node.marker = self.list_marker(role, style, &inherited, path)?;
                nodes.push(node);
                let is_list = self.open_list(view, path)?;
                let inherited = if is_list {
                    let computed = self.styles.pools.computed(style);
                    Cow::Owned(inherited.into_owned().into_list(computed))
                } else {
                    inherited
                };
                self.children(&view.children, path, &inherited, style, nodes)?;
                if is_list {
                    self.lists.pop();
                }
                if !(is_list && view.children.is_empty()) {
                    self.check_list(style, marked, path)?;
                }
            }
            Node::Text(text) => {
                let direction = parent.resolve_dir(text.dir, || {
                    first_strong_direction(&text.text.literal_text())
                });
                let context = context.with_direction(direction.layout());
                let style = self.node(
                    text.class_name.as_deref(),
                    text.style.as_deref(),
                    &context,
                    parent,
                    path,
                )?;
                let inherited = parent.text_child(
                    self.styles.pools.computed(style),
                    direction,
                    text.lang.as_deref(),
                );
                if inherited.hyphens == SpecifiedHyphens::Auto {
                    self.check_hyphenation(inherited.lang.as_deref(), path)?;
                }
                self.check_between(style, BetweenUse::of_text(&text.text), path)?;
                self.check_background(style, false, path)?;
                let mut node = self.styles.node(&inherited, style, true)?;
                let marked = self.marked_items;
                node.marker = self.list_marker(text.role.as_deref(), style, &inherited, path)?;
                self.check_list(style, marked, path)?;
                let mut inline = Vec::new();
                self.inline_styles(&text.text, path, &inherited, &mut inline)?;
                if !inline.is_empty() || text.text.has_notes() {
                    node.inline = Some(self.styles.add_inline(inline.into_boxed_slice())?);
                }
                nodes.push(node);
            }
            Node::Image(ImageNode {
                class_name, style, ..
            })
            | Node::Svg(SvgNode {
                class_name, style, ..
            }) => {
                let style = self.node(
                    class_name.as_deref(),
                    style.as_deref(),
                    context,
                    parent,
                    path,
                )?;
                self.check_between(style, BetweenUse::NoChildren, path)?;
                self.check_background(style, false, path)?;
                let inherited = parent.child(self.styles.pools.computed(style));
                nodes.push(self.styles.node(&inherited, style, false)?);
            }
            Node::Table(table) => {
                let direction = parent.resolve_dir(table.dir, || table_auto_direction(table));
                let context = context.with_direction(direction.layout());
                let style = self.table_node(
                    table.class_name.as_deref(),
                    table.style.as_deref(),
                    &context,
                    parent,
                    path,
                )?;
                self.check_between(style, BetweenUse::TableParts, path)?;
                self.check_background(style, false, path)?;
                // Cells inherit the table's direction, not `auto` itself.
                let inherited = parent.table_child(
                    self.styles.pools.computed(style),
                    Some(NodeDirection {
                        auto: false,
                        ..direction
                    }),
                    table.lang.as_deref(),
                );
                let index = nodes.len();
                nodes.push(self.styles.node(&inherited, style, false)?);
                let table_style = self.inside(style, |styler| {
                    styler.table(table, path, &inherited, style, nodes)
                })?;
                if let Some(node) = nodes.get_mut(index) {
                    node.table = Some(self.styles.add_table(table_style)?);
                }
            }
        }
        Ok(())
    }

    fn inline_styles(
        &mut self,
        text: &TextContent,
        path: &dyn Display,
        parent: &Inherited,
        output: &mut Vec<StyledInline>,
    ) -> Result<(), Error> {
        let TextContent::Parts(parts) = text else {
            return Ok(());
        };
        let spans = parts
            .iter()
            .enumerate()
            .filter_map(|(index, part)| match part {
                TextPart::Span(span) => Some((index, span)),
                TextPart::Text(_) | TextPart::Field(_) | TextPart::Note(_) => None,
            });
        let count = spans.clone().count();
        for (index, (part_index, span)) in spans.enumerate() {
            let path = &format_args!("{path}.text[{part_index}]");
            let context = NodeContext::new(index, count, parent.layout_direction());
            let style = self.node(
                span.class_name.as_deref(),
                span.style.as_deref(),
                &context,
                parent,
                path,
            )?;
            self.check_between(style, BetweenUse::of_text(&span.text), path)?;
            self.check_background(style, false, path)?;
            self.check_inline(style, path)?;
            let computed = self.styles.pools.computed(style);
            let inherited = parent.span(computed, span.lang.as_deref());
            let background = computed
                .background_color
                .map(|color| color.resolve(inherited.color))
                .filter(|color| color.a > 0.0);
            let opacity = computed.opacity.unwrap_or(1.0);
            if inherited.hyphens == SpecifiedHyphens::Auto {
                self.check_hyphenation(inherited.lang.as_deref(), path)?;
            }
            output.push(StyledInline {
                computed: style,
                text: self.styles.text(&inherited)?,
                background,
                opacity,
                visible: inherited.visible,
            });
            self.inline_styles(&span.text, path, &inherited, output)?;
        }
        Ok(())
    }

    /// The computed style of one node below `parent` from its class list
    /// and typed style; reports their problems, including the font size
    /// and line height they resolve to below `parent`.
    fn node(
        &mut self,
        class_name: Option<&str>,
        style: Option<&Style>,
        context: &NodeContext,
        parent: &Inherited,
        path: &dyn Display,
    ) -> Result<ComputedId, Error> {
        self.styled(class_name, style, context, parent, path, false)
    }

    /// [`Self::node`] for a table, which has more classes.
    fn table_node(
        &mut self,
        class_name: Option<&str>,
        style: Option<&Style>,
        context: &NodeContext,
        parent: &Inherited,
        path: &dyn Display,
    ) -> Result<ComputedId, Error> {
        self.styled(class_name, style, context, parent, path, true)
    }

    #[inline]
    fn styled(
        &mut self,
        class_name: Option<&str>,
        style: Option<&Style>,
        context: &NodeContext,
        parent: &Inherited,
        path: &dyn Display,
        is_table: bool,
    ) -> Result<ComputedId, Error> {
        let id = self.computed_style(class_name, style, context, path)?;
        // Nothing to report about a node without a style.
        if id == UNSTYLED {
            return Ok(id);
        }
        let sizes = TextSizes::of(self.styles.pools.computed(id), parent);
        self.check_text_size(parent, sizes, path)?;
        if parent.columns != ColumnRole::Outside {
            self.check_columns(id, path)?;
        }
        if !is_table && self.styles.pools.computed(id).border_collapse.is_some() {
            let message = "`border-collapse` and `border-separate` apply to a whole table; use them on the `Table`";
            let warning = Warning::new(WarningCode::UnsupportedClass, message);
            self.report(warning, "border-collapse", path)?;
        }
        Ok(id)
    }

    /// `UNSUPPORTED_CLASS` for columns of a node that is in a column.
    fn check_columns(&mut self, style: ComputedId, path: &dyn Display) -> Result<(), Error> {
        let computed = self.styles.pools.computed(style);
        if computed.block_columns().is_none() {
            return Ok(());
        }
        let message = "columns inside of columns are not supported; the content of this box stays in the column around it";
        let warning = Warning::new(WarningCode::UnsupportedClass, message);
        self.report(warning, "columns", path)
    }

    /// Reports `space-*` and `divide-*` on a node with children of the kind
    /// `children` if they do nothing there.
    pub(super) fn check_between(
        &mut self,
        style: ComputedId,
        children: BetweenUse,
        path: &dyn Display,
    ) -> Result<(), Error> {
        let Some(between) = &self.styles.pools.computed(style).between else {
            return Ok(());
        };
        let (code, message) = match children {
            BetweenUse::InlineText => (
                WarningCode::UnsupportedClass,
                "`space-*` and `divide-*` do not apply to inline text; put separate texts into a `View` with `flex`",
            ),
            BetweenUse::NoChildren => (
                WarningCode::NoEffect,
                "`space-*` and `divide-*` have no effect here: there are no children to put space or lines between",
            ),
            BetweenUse::TableParts if between.has_space() => (
                WarningCode::NoEffect,
                "`space-*` has no effect in a table, whose rows and cells have no margins; use `gap-*` on the table",
            ),
            BetweenUse::TableParts => return Ok(()),
        };
        self.report(Warning::new(code, message), "between", path)
    }

    /// Reports the classes that place an image on a node without one.
    pub(super) fn check_background(
        &mut self,
        style: ComputedId,
        has_image: bool,
        path: &dyn Display,
    ) -> Result<(), Error> {
        if has_image || self.styles.pools.computed(style).background.is_none() {
            return Ok(());
        }
        self.report(
            Warning::new(
                WarningCode::NoEffect,
                "`bg-cover` and other classes that place an image have no effect here; name the image with the `background` property of a `View`, `Page`, `Row` or `Cell`",
            ),
            "background",
            path,
        )
    }

    /// Reports what the style of a span asks for and inline text does not have.
    fn check_inline(&mut self, style: ComputedId, path: &dyn Display) -> Result<(), Error> {
        if style == UNSTYLED {
            return Ok(());
        }
        let names = inline_text::without_effect(self.styles.pools.computed(style));
        let Some((last, others)) = names.split_last() else {
            return Ok(());
        };
        let list = if others.is_empty() {
            format!("`{last}` has")
        } else {
            format!("`{}` and `{last}` have", others.join("`, `"))
        };
        let message = format!(
            "{list} no effect on inline text, which is a `Text` or `Link` inside of a `Text`; use a `View` or a `Text` of its own"
        );
        self.report(Warning::new(WarningCode::NoEffect, message), "inline", path)
    }

    /// The computed style of one node from its class list and typed style.
    fn computed_style(
        &mut self,
        class_name: Option<&str>,
        style: Option<&Style>,
        context: &NodeContext,
        path: &dyn Display,
    ) -> Result<ComputedId, Error> {
        // What the parent sets goes through the cascade of a class list.
        let class_name = class_name.or(context.between.map(|_| ""));
        if style.is_none() {
            let Some(name) = class_name else {
                return Ok(UNSTYLED);
            };
            if let Some(class) = self.class_lists.get_mut(name) {
                return class.resolve(context, &mut self.styles);
            }
        }
        let transient = if let Some(name) = class_name
            && !self.class_lists.contains_key(name)
        {
            let list = self.system.class_list(name);
            for issue in list.issues() {
                let warning = Warning::new(issue.code, issue.message.clone())
                    .with_class(issue.class.as_ref())
                    .with_suggestion(issue.suggestion.clone());
                self.report(warning, issue.class.as_ref(), path)?;
            }
            if self.class_lists.len() < MAX_RENDER_CLASS_LISTS {
                let computed = vec![None; list.memo_len()].into_boxed_slice();
                let entry = LocalClassEntry {
                    list,
                    computed,
                    between: HashMap::new(),
                };
                self.class_lists.insert(name.into(), entry);
                None
            } else {
                Some(list)
            }
        } else {
            None
        };
        let inline = match style {
            Some(style) => {
                let (decls, issues) = inline::declarations(style, self.system.theme());
                for issue in issues {
                    let warning = Warning::new(WarningCode::InvalidValue, issue.message);
                    self.report(
                        warning,
                        issue.property,
                        &format_args!("{path}.style.{}", issue.property),
                    )?;
                }
                decls
            }
            None => Vec::new(),
        };
        let between = context
            .between
            .and_then(|parent| self.styles.pools.computed(parent).between.as_deref());
        if let Some(list) = transient {
            let computed = if inline.is_empty() && between.is_none() {
                list.resolve_at(context, list.context_index(context))
            } else {
                Arc::new(list.compute_child(between, context, &inline))
            };
            return self.styles.add_computed(computed);
        }
        let class = class_name.and_then(|name| self.class_lists.get_mut(name));
        Ok(match (class, inline.is_empty()) {
            (Some(class), true) => class.resolve(context, &mut self.styles)?,
            (Some(class), false) => {
                let computed = class.list.compute_child(between, context, &inline);
                self.styles.add_computed(Arc::new(computed))?
            }
            (None, false) => {
                let mut cascade = Cascade::default();
                for decl in &inline {
                    cascade.apply(decl, Origin::Inline, context.direction);
                }
                self.styles.add_computed(Arc::new(cascade.finish()))?
            }
            (None, true) => UNSTYLED,
        })
    }

    /// `INVALID_VALUE` for a font size or line height in `sizes`, below
    /// `parent`, that text cannot render, as for other invalid values: the node keeps its parent's value
    /// ([`Inherited::compute_child`]) instead of failing the render.
    fn check_text_size(
        &mut self,
        parent: &Inherited,
        sizes: TextSizes,
        path: &dyn Display,
    ) -> Result<(), Error> {
        if let Err(points) = sizes.font_size {
            let message = format!(
                "font size {points} pt is outside 0 to {MAX_FONT_SIZE} pt; the inherited {} pt applies",
                parent.font_size
            );
            let warning = Warning::new(WarningCode::InvalidValue, message);
            self.report(warning, "font-size", path)?;
        }
        if let Err(points) = sizes.line_height {
            let message =
                format!("line height {points} pt is not finite; the inherited line height applies");
            let warning = Warning::new(WarningCode::InvalidValue, message);
            self.report(warning, "line-height", path)?;
        }
        Ok(())
    }

    /// `NO_EFFECT` for `hyphens: auto` on a text without a language or in a
    /// language without embedded patterns: only soft hyphens break there.
    fn check_hyphenation(&mut self, lang: Option<&str>, path: &dyn Display) -> Result<(), Error> {
        let message = match lang {
            None => {
                "`hyphens: auto` needs a language: set `lang` on the document, a view or the text"
                    .to_owned()
            }
            Some(lang) if hyphenation_patterns(lang).is_none() => format!(
                "`hyphens: auto` has no effect for `{lang}`: hyphenation patterns are embedded for {HYPHENATION_LANGUAGES}"
            ),
            Some(_) => return Ok(()),
        };
        self.report(
            Warning::new(WarningCode::NoEffect, message),
            "hyphens",
            path,
        )
    }

    fn report(&mut self, warning: Warning, source: &str, path: &dyn Display) -> Result<(), Error> {
        if self.strict && warning.code().is_strict_error() {
            return Err(Error::strict(warning.code(), warning.detail()).at(path.to_string()));
        }
        let key = (
            warning.code(),
            source.to_owned(),
            warning.message().to_owned(),
        );
        if self.reported.insert(key) {
            self.warnings.push(warning.at(path.to_string()));
        }
        Ok(())
    }
}
