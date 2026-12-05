//! Styling a whole IR document: each node's class list and typed `style`
//! through the cascade, inheritance from page to view to text, and warnings
//! with IR paths. `strict` turns `UNKNOWN_CLASS`, `INVALID_VALUE` and
//! `UNSUPPORTED_CLASS` into errors.
//!
//! Layout reads the computed style of every node (box, flex, grid and paging
//! properties), the inherited font size and color that resolve `em` lengths
//! and `currentColor`, and the inherited text properties, which feed the text
//! pipeline's [`ParagraphStyle`].

use std::collections::HashSet;
use std::sync::{Arc, LazyLock};

use super::StyleSystem;
use super::color::Rgba;
use super::computed::{Cascade, ComputedStyle, Origin};
use super::decl::{
    Direction, FontStyle as SpecifiedFontStyle, Hyphens as SpecifiedHyphens,
    LineHeight as SpecifiedLineHeight, Position, TextAlign as SpecifiedTextAlign,
    TextDecorationLine, TextTransform, TextWrapStyle as SpecifiedTextWrapStyle,
};
use super::inline;
use super::units::Length;
use super::variant::NodeContext;
use crate::error::Error;
use crate::ir::{Dir, Document, FontSynthesis, Node, RowChild, Style, TableChild};
use crate::text::{
    FontStyle, FontVariation, HYPHENATION_LANGUAGES, Hyphens, NumericVariants, ParagraphStyle,
    TextAlign, TextDirection, TextWrapStyle, first_strong_direction, hyphenation_patterns,
};
use crate::warning::{Warning, WarningCode};

mod table;

pub(crate) use table::{ColumnWidth, TableStyle};

/// Tailwind's preflight sets `line-height: 1.5` on the root element.
const ROOT_LINE_HEIGHT: f32 = 1.5;

/// CSS initial values of `widows` and `orphans`.
const DEFAULT_WIDOWS: u16 = 2;
const DEFAULT_ORPHANS: u16 = 2;

/// The style of a node without `className` and `style`.
static UNSTYLED: LazyLock<Arc<ComputedStyle>> = LazyLock::new(Arc::default);

/// What layout needs from styling, per page in document order.
pub(crate) struct DocumentStyles {
    pub(crate) pages: Vec<PageStyle>,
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

/// What layout needs from one node's style.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NodeStyle {
    pub(crate) computed: Arc<ComputedStyle>,
    /// The node's font size in points; `em` lengths resolve against it.
    pub(crate) font_size: f32,
    /// The node's `color`; `currentColor` borders and backgrounds use it.
    pub(crate) color: Rgba,
    /// Inherited `widows` and `orphans` (CSS Fragmentation 3).
    pub(crate) widows: u16,
    pub(crate) orphans: u16,
    /// The node's direction (`dir`): flex rows, grid and table columns and
    /// block alignment run right to left for `Rtl`.
    pub(crate) direction: Direction,
    /// Inherited text properties of a text node; `None` for views and pages.
    pub(crate) text: Option<Arc<TextStyle>>,
    /// Column widths of a table node; `None` for other nodes.
    pub(crate) table: Option<Box<TableStyle>>,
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
}

/// The text decoration lines a text draws and their colors: its own and
/// those its ancestors propagate to it (CSS Text Decoration 3, §2.1).
/// A descendant cannot remove them (`no-underline` only stops its own);
/// absolutely positioned boxes do not receive them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct TextDecorations {
    pub(crate) underline: Option<Rgba>,
    pub(crate) overline: Option<Rgba>,
    pub(crate) line_through: Option<Rgba>,
}

impl TextDecorations {
    pub(crate) fn is_empty(&self) -> bool {
        self.underline.is_none() && self.overline.is_none() && self.line_through.is_none()
    }
}

/// Inherited properties as CSS computes them: a unitless line height
/// inherits as a multiplier, a length as an absolute value.
#[derive(Debug, Clone, PartialEq)]
struct Inherited {
    font_family: Option<Arc<[Box<str>]>>,
    font_weight: u16,
    font_style: SpecifiedFontStyle,
    font_synthesis: FontSynthesis,
    /// `font-stretch` percentage.
    font_stretch: f32,
    /// `font-variation-settings`; `None` is `normal`.
    font_variations: Option<Arc<[FontVariation]>>,
    /// The direction an ancestor's (or the node's own) `dir` set; `None`
    /// without any `dir`, where layout runs left to right and every line of
    /// text detects its own direction.
    direction: Option<Direction>,
    /// Whether the node's own `dir` is `auto`: a text node then detects its
    /// direction per line.
    auto_text: bool,
    font_size: f32,
    line_height: InheritedLineHeight,
    text_align: Option<SpecifiedTextAlign>,
    color: Rgba,
    /// `letter-spacing` in points: `em` resolves where it is specified.
    letter_spacing: f32,
    text_transform: TextTransform,
    hyphens: SpecifiedHyphens,
    text_wrap_style: SpecifiedTextWrapStyle,
    widows: u16,
    orphans: u16,
    numeric: NumericVariants,
    decorations: TextDecorations,
    /// `lang` of the nearest node that sets one, or the document's; only
    /// checked against `hyphens: auto` here (layout passes it on itself).
    lang: Option<Arc<str>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum InheritedLineHeight {
    Normal,
    Multiplier(f32),
    Points(f32),
}

/// A node's direction from its own or an ancestor's `dir`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct NodeDirection {
    /// `None` without any `dir`.
    direction: Option<Direction>,
    /// Whether the node's own `dir` is `auto`.
    auto: bool,
}

impl NodeDirection {
    fn layout(self) -> Direction {
        self.direction.unwrap_or_default()
    }
}

/// The direction of the first strong character in the text of `nodes`
/// (HTML's `dir="auto"` on a container): text nodes in document order,
/// skipping subtrees with a `dir` of their own.
fn auto_direction(nodes: &[Node]) -> Option<TextDirection> {
    nodes.iter().find_map(|node| match node {
        Node::Text(text) if text.dir.is_none() => first_strong_direction(&text.text.literal()),
        Node::View(view) if view.dir.is_none() => auto_direction(&view.children),
        Node::Table(table) if table.dir.is_none() => table_auto_direction(table),
        Node::Text(_) | Node::View(_) | Node::Table(_) | Node::Image(_) | Node::Svg(_) => None,
    })
}

/// [`auto_direction`] of an element table's cells; the cells of a data
/// table are not read.
fn table_auto_direction(table: &crate::ir::TableNode) -> Option<TextDirection> {
    table.children.iter().find_map(|TableChild::Row(row)| {
        row.children.iter().find_map(|RowChild::Cell(cell)| {
            if cell.dir.is_none() {
                auto_direction(&cell.children)
            } else {
                None
            }
        })
    })
}

impl Inherited {
    /// The child's inherited values after applying its computed style.
    fn child(&self, style: &ComputedStyle) -> Self {
        let font_size = style.font_size.map_or(self.font_size, |size| {
            // `%` and `em` in `font-size` refer to the parent's font size.
            let points = size.resolve(self.font_size, self.font_size);
            if points.is_finite() {
                points.max(0.0)
            } else {
                self.font_size
            }
        });
        let line_height = match style.line_height {
            None => self.line_height,
            Some(SpecifiedLineHeight::Normal) => InheritedLineHeight::Normal,
            Some(SpecifiedLineHeight::Multiplier(multiplier)) => {
                InheritedLineHeight::Multiplier(multiplier)
            }
            // `%` and `em` in `line-height` refer to the element's own font size.
            Some(SpecifiedLineHeight::Length(length)) => {
                InheritedLineHeight::Points(length.resolve(font_size, font_size).max(0.0))
            }
        };
        let color = style
            .color
            .map_or(self.color, |color| color.resolve(self.color));
        let mut decorations = if style.position == Some(Position::Absolute) {
            TextDecorations::default()
        } else {
            self.decorations
        };
        let line_color = style
            .text_decoration_color
            .map_or(color, |line| line.resolve(color));
        match style.text_decoration_line {
            Some(TextDecorationLine::Underline) => decorations.underline = Some(line_color),
            Some(TextDecorationLine::Overline) => decorations.overline = Some(line_color),
            Some(TextDecorationLine::LineThrough) => decorations.line_through = Some(line_color),
            Some(TextDecorationLine::None) | None => {}
        }
        Self {
            font_family: style
                .font_family
                .clone()
                .or_else(|| self.font_family.clone()),
            font_weight: style.font_weight.unwrap_or(self.font_weight),
            font_style: style.font_style.unwrap_or(self.font_style),
            font_synthesis: style.font_synthesis.unwrap_or(self.font_synthesis),
            font_stretch: style.font_stretch.unwrap_or(self.font_stretch),
            font_variations: style
                .font_variation_settings
                .clone()
                .or_else(|| self.font_variations.clone()),
            direction: self.direction,
            auto_text: false,
            font_size,
            line_height,
            text_align: style.text_align.or(self.text_align),
            color,
            // Percentages refer to the font size (CSS Text 4).
            letter_spacing: style.letter_spacing.map_or(self.letter_spacing, |spacing| {
                let points = spacing.resolve(font_size, font_size);
                if points.is_finite() { points } else { 0.0 }
            }),
            text_transform: style.text_transform.unwrap_or(self.text_transform),
            hyphens: style.hyphens.unwrap_or(self.hyphens),
            text_wrap_style: style.text_wrap_style.unwrap_or(self.text_wrap_style),
            // `widows-0` is invalid CSS; the class parser only accepts counts from 1.
            widows: style.widows.unwrap_or(self.widows).max(1),
            orphans: style.orphans.unwrap_or(self.orphans).max(1),
            // An element's own numeric utilities replace the inherited value.
            numeric: style.numeric.unwrap_or(self.numeric),
            decorations,
            lang: self.lang.clone(),
        }
    }

    /// The same values with the node's own `lang`, if it sets one.
    pub(super) fn with_lang(mut self, lang: Option<&str>) -> Self {
        if let Some(lang) = lang {
            self.lang = Some(Arc::from(lang));
        }
        self
    }

    fn node_style(&self, computed: Arc<ComputedStyle>, text: Option<TextStyle>) -> NodeStyle {
        NodeStyle {
            computed,
            font_size: self.font_size,
            color: self.color,
            widows: self.widows,
            orphans: self.orphans,
            direction: self.layout_direction(),
            text: text.map(Arc::new),
            table: None,
        }
    }

    /// The direction layout and the `rtl:`/`ltr:` variants use: left to
    /// right without any `dir`.
    fn layout_direction(&self) -> Direction {
        self.direction.unwrap_or_default()
    }

    /// The direction of a node with the `dir` attribute `dir`, and whether
    /// it is `auto`. `content` gives the direction of the node's first strong
    /// character for `auto`; without one, `auto` is left to right, as in
    /// HTML.
    fn resolve_dir(
        &self,
        dir: Option<Dir>,
        content: impl FnOnce() -> Option<TextDirection>,
    ) -> NodeDirection {
        match dir {
            None => NodeDirection {
                direction: self.direction,
                auto: false,
            },
            Some(Dir::Ltr) => NodeDirection {
                direction: Some(Direction::Ltr),
                auto: false,
            },
            Some(Dir::Rtl) => NodeDirection {
                direction: Some(Direction::Rtl),
                auto: false,
            },
            Some(Dir::Auto) => NodeDirection {
                direction: Some(match content() {
                    Some(TextDirection::Rtl) => Direction::Rtl,
                    Some(TextDirection::Ltr | TextDirection::Auto) | None => Direction::Ltr,
                }),
                auto: true,
            },
        }
    }

    /// These values with the node's own direction.
    fn with_direction(mut self, node: NodeDirection) -> Self {
        self.direction = node.direction;
        self.auto_text = node.auto;
        self
    }

    fn text_style(&self) -> TextStyle {
        let paragraph = ParagraphStyle {
            font_family: self
                .font_family
                .iter()
                .flat_map(|families| families.iter())
                .map(|family| family.to_string())
                .collect(),
            font_weight: self.font_weight,
            font_style: match self.font_style {
                SpecifiedFontStyle::Normal => FontStyle::Normal,
                SpecifiedFontStyle::Italic => FontStyle::Italic,
            },
            font_synthesis: self.font_synthesis,
            font_stretch: self.font_stretch,
            font_variations: self
                .font_variations
                .as_deref()
                .map(<[FontVariation]>::to_vec)
                .unwrap_or_default(),
            // Without a `dir`, or with `dir="auto"` on the text itself,
            // every line of input detects its own direction.
            direction: match (self.auto_text, self.direction) {
                (true, _) | (false, None) => TextDirection::Auto,
                (false, Some(Direction::Ltr)) => TextDirection::Ltr,
                (false, Some(Direction::Rtl)) => TextDirection::Rtl,
            },
            font_size: self.font_size,
            text_align: match self.text_align {
                Some(SpecifiedTextAlign::Left) => TextAlign::Left,
                Some(SpecifiedTextAlign::Right) => TextAlign::Right,
                Some(SpecifiedTextAlign::Center) => TextAlign::Center,
                Some(SpecifiedTextAlign::End) => TextAlign::End,
                Some(SpecifiedTextAlign::Justify) => TextAlign::Justify,
                Some(SpecifiedTextAlign::Start) | None => TextAlign::Start,
            },
            letter_spacing: self.letter_spacing,
            hyphens: match self.hyphens {
                SpecifiedHyphens::None => Hyphens::None,
                SpecifiedHyphens::Manual => Hyphens::Manual,
                SpecifiedHyphens::Auto => Hyphens::Auto,
            },
            text_wrap_style: match self.text_wrap_style {
                SpecifiedTextWrapStyle::Auto => TextWrapStyle::Auto,
                SpecifiedTextWrapStyle::Balance => TextWrapStyle::Balance,
                SpecifiedTextWrapStyle::Pretty => TextWrapStyle::Pretty,
            },
            numeric: self.numeric,
            ..ParagraphStyle::default()
        };
        TextStyle {
            paragraph,
            line_height: match self.line_height {
                InheritedLineHeight::Normal => LineHeight::Normal,
                InheritedLineHeight::Multiplier(multiplier) => {
                    LineHeight::Points(multiplier * self.font_size)
                }
                InheritedLineHeight::Points(points) => LineHeight::Points(points),
            },
            color: self.color,
            text_transform: self.text_transform,
            decorations: self.decorations,
        }
    }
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
    };
    let mut root = Inherited {
        font_family: None,
        font_weight: 400,
        font_style: SpecifiedFontStyle::Normal,
        font_synthesis: FontSynthesis::None,
        font_stretch: 100.0,
        font_variations: None,
        direction: None,
        auto_text: false,
        font_size: system.theme().units().root_font_size_pt,
        line_height: InheritedLineHeight::Multiplier(ROOT_LINE_HEIGHT),
        text_align: None,
        color: Rgba::BLACK,
        letter_spacing: 0.0,
        text_transform: TextTransform::None,
        hyphens: SpecifiedHyphens::Manual,
        text_wrap_style: SpecifiedTextWrapStyle::Auto,
        widows: DEFAULT_WIDOWS,
        orphans: DEFAULT_ORPHANS,
        numeric: NumericVariants::default(),
        decorations: TextDecorations::default(),
        lang: document.meta.lang.as_deref().map(Arc::from),
    };
    // The document's `dir` is the direction of every page.
    let direction = root.resolve_dir(document.meta.dir, || {
        document
            .pages
            .iter()
            .find_map(|page| auto_direction(&page.children))
    });
    root.direction = direction.direction;
    let count = document.pages.len();
    let mut pages = Vec::with_capacity(count);
    for (index, page) in document.pages.iter().enumerate() {
        let path = format!("pages[{index}]");
        let context = NodeContext::new(index, count, root.layout_direction());
        let style = styler.node(
            page.class_name.as_deref(),
            page.style.as_deref(),
            &context,
            &path,
        )?;
        let inherited = root.child(&style);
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
            top: side(style.padding.top),
            right: side(style.padding.right),
            bottom: side(style.padding.bottom),
            left: side(style.padding.left),
        };
        let background = style
            .background_color
            .map(|color| color.resolve(inherited.color))
            .filter(|color| color.a > 0.0);
        let mut nodes = Vec::new();
        styler.children(&page.children, &path, &inherited, &mut nodes)?;
        let mut regions = Vec::new();
        for (slot, node) in page.regions() {
            let mut region_nodes = Vec::new();
            let context = NodeContext::new(0, 1, inherited.layout_direction());
            styler.node_styles(
                node,
                &slot.path(index),
                &context,
                &inherited,
                &mut region_nodes,
            )?;
            regions.push(RegionStyle {
                root: inherited.node_style(Arc::clone(&UNSTYLED), None),
                nodes: region_nodes,
            });
        }
        pages.push(PageStyle {
            padding,
            background,
            node: inherited.node_style(style, None),
            nodes,
            regions,
        });
    }
    Ok((DocumentStyles { pages }, styler.warnings))
}

struct Styler<'s> {
    system: &'s StyleSystem,
    strict: bool,
    warnings: Vec<Warning>,
    /// Reported problems, so a class repeated on 10,000 rows warns once.
    reported: HashSet<(WarningCode, String, String)>,
}

impl Styler<'_> {
    fn children(
        &mut self,
        children: &[Node],
        parent_path: &str,
        parent: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let count = children.len();
        for (index, child) in children.iter().enumerate() {
            let path = format!("{parent_path}.children[{index}]");
            let context = NodeContext::new(index, count, parent.layout_direction());
            self.node_styles(child, &path, &context, parent, nodes)?;
        }
        Ok(())
    }

    /// Styles `node` at `path` and its subtree, in pre-order. A node's own
    /// `dir` applies to its variants and logical sides.
    fn node_styles(
        &mut self,
        child: &Node,
        path: &str,
        context: &NodeContext,
        parent: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        match child {
            Node::View(view) => {
                let direction = parent.resolve_dir(view.dir, || auto_direction(&view.children));
                let context = context.with_direction(direction.layout());
                let style = self.node(
                    view.class_name.as_deref(),
                    view.style.as_deref(),
                    &context,
                    path,
                )?;
                let inherited = parent
                    .child(&style)
                    .with_direction(direction)
                    .with_lang(view.lang.as_deref());
                nodes.push(inherited.node_style(style, None));
                self.children(&view.children, path, &inherited, nodes)?;
            }
            Node::Text(text) => {
                let direction =
                    parent.resolve_dir(text.dir, || first_strong_direction(&text.text.literal()));
                let context = context.with_direction(direction.layout());
                let style = self.node(
                    text.class_name.as_deref(),
                    text.style.as_deref(),
                    &context,
                    path,
                )?;
                let inherited = parent
                    .child(&style)
                    .with_direction(direction)
                    .with_lang(text.lang.as_deref());
                if inherited.hyphens == SpecifiedHyphens::Auto {
                    self.check_hyphenation(inherited.lang.as_deref(), path)?;
                }
                let text = inherited.text_style();
                nodes.push(inherited.node_style(style, Some(text)));
            }
            Node::Image(image) => {
                let style = self.node(
                    image.class_name.as_deref(),
                    image.style.as_deref(),
                    context,
                    path,
                )?;
                let inherited = parent.child(&style);
                nodes.push(inherited.node_style(style, None));
            }
            Node::Svg(svg) => {
                let style = self.node(
                    svg.class_name.as_deref(),
                    svg.style.as_deref(),
                    context,
                    path,
                )?;
                let inherited = parent.child(&style);
                nodes.push(inherited.node_style(style, None));
            }
            Node::Table(table) => {
                let direction = parent.resolve_dir(table.dir, || table_auto_direction(table));
                let context = context.with_direction(direction.layout());
                let style = self.node(
                    table.class_name.as_deref(),
                    table.style.as_deref(),
                    &context,
                    path,
                )?;
                // Cells inherit the table's direction, not `auto` itself.
                let inherited = parent
                    .child(&style)
                    .with_direction(NodeDirection {
                        auto: false,
                        ..direction
                    })
                    .with_lang(table.lang.as_deref());
                let index = nodes.len();
                nodes.push(inherited.node_style(style, None));
                let table_style = self.table(table, path, &inherited, nodes)?;
                if let Some(node) = nodes.get_mut(index) {
                    node.table = Some(Box::new(table_style));
                }
            }
        }
        Ok(())
    }

    /// The computed style of one node from its class list and typed style.
    fn node(
        &mut self,
        class_name: Option<&str>,
        style: Option<&Style>,
        context: &NodeContext,
        path: &str,
    ) -> Result<Arc<ComputedStyle>, Error> {
        let class_list = class_name.map(|class_name| self.system.class_list(class_name));
        if let Some(class_list) = &class_list {
            for issue in class_list.issues() {
                let warning = Warning::new(issue.code, issue.message.clone())
                    .at(path)
                    .with_class(issue.class.as_ref())
                    .with_suggestion(issue.suggestion.clone());
                self.report(warning, issue.class.as_ref())?;
            }
        }
        let inline = match style {
            Some(style) => {
                let (decls, issues) = inline::declarations(style, self.system.theme());
                for issue in issues {
                    let warning = Warning::new(WarningCode::InvalidValue, issue.message)
                        .at(format!("{path}.style.{}", issue.property));
                    self.report(warning, issue.property)?;
                }
                decls
            }
            None => Vec::new(),
        };
        Ok(match (class_list, inline.is_empty()) {
            (Some(class_list), true) => class_list.resolve(context),
            (Some(class_list), false) => Arc::new(class_list.compute(context, &inline)),
            (None, false) => {
                let mut cascade = Cascade::default();
                for decl in &inline {
                    cascade.apply(decl, Origin::Inline, context.direction);
                }
                Arc::new(cascade.finish())
            }
            (None, true) => Arc::clone(&UNSTYLED),
        })
    }

    /// `NO_EFFECT` for `hyphens: auto` on a text without a language or in a
    /// language without embedded patterns: only soft hyphens break there.
    fn check_hyphenation(&mut self, lang: Option<&str>, path: &str) -> Result<(), Error> {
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
            Warning::new(WarningCode::NoEffect, message).at(path),
            "hyphens",
        )
    }

    fn report(&mut self, warning: Warning, source: &str) -> Result<(), Error> {
        if self.strict && warning.code().is_strict_error() {
            let mut error = Error::strict(warning.code(), warning.detail());
            if let Some(path) = warning.path() {
                error = error.at(path);
            }
            return Err(error);
        }
        let key = (
            warning.code(),
            source.to_owned(),
            warning.message().to_owned(),
        );
        if self.reported.insert(key) {
            self.warnings.push(warning);
        }
        Ok(())
    }
}
