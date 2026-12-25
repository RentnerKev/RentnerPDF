//! Styling a whole IR document: each node's class list and typed `style`
//! through the cascade, inheritance from page to view to text, and warnings
//! with IR paths. `strict` turns `UNKNOWN_CLASS`, `INVALID_VALUE` and
//! `UNSUPPORTED_CLASS` into errors.
//!
//! Layout reads the computed style of every node (box, flex, grid and paging
//! properties), the inherited font size and color that resolve `em` lengths
//! and `currentColor`, and the inherited text properties, which feed the text
//! pipeline's [`ParagraphStyle`].

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::sync::Arc;

use super::color::Rgba;
use super::computed::{Cascade, ComputedStyle, Origin};
use super::decl::{
    Direction, FontStyle as SpecifiedFontStyle, Hyphens as SpecifiedHyphens,
    LineHeight as SpecifiedLineHeight, Overflow, Position, TextAlign as SpecifiedTextAlign,
    TextDecorationLine, TextOverflow, TextTransform, TextWrapStyle as SpecifiedTextWrapStyle,
};
use super::inline;
use super::units::Length;
use super::variant::NodeContext;
use super::{ClassList, StyleSystem};
use crate::error::Error;
use crate::ir::{
    Dir, Document, FontSynthesis, ImageNode, Node, OverflowWrap, RowChild, Style, SvgNode,
    TableChild, TextContent, TextPart, WordBreak,
};
use crate::text::{
    FontStyle, FontVariation, HYPHENATION_LANGUAGES, Hyphens, MAX_FONT_SIZE, NumericVariants,
    ParagraphStyle, TextAlign, TextDirection, TextIndent, TextWrapMode, TextWrapStyle, Truncation,
    WhiteSpaceCollapse, first_strong_direction, hyphenation_patterns,
};
use crate::warning::{Warning, WarningCode};

mod pools;
mod table;

pub(crate) use pools::{ComputedId, NodeStyle, StylePools, TextStyleId};
use pools::{StyleBuilder, UNSTYLED};

pub(crate) use table::{ColumnWidth, TableStyle};

/// Tailwind's preflight sets `line-height: 1.5` on the root element.
const ROOT_LINE_HEIGHT: f32 = 1.5;

/// CSS initial values of `widows` and `orphans`.
const DEFAULT_WIDOWS: u16 = 2;
const DEFAULT_ORPHANS: u16 = 2;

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
#[derive(Debug, Clone)]
struct Inherited {
    /// Set when text first uses these effective properties.
    cached_text_style: Cell<Option<TextStyleId>>,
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
    /// text detects its own direction. `auto` when the node's own `dir` is
    /// `auto`: a text node then detects its direction per line.
    dir: NodeDirection,
    font_size: f32,
    line_height: InheritedLineHeight,
    text_align: Option<SpecifiedTextAlign>,
    color: Rgba,
    /// The absolute part of `letter-spacing` in points: `em` resolves where
    /// it is specified.
    letter_spacing: f32,
    /// The percentage part of `letter-spacing`: it inherits as a
    /// percentage and resolves against each text's own font size.
    letter_spacing_percent: f32,
    /// As with `letter-spacing`, only `em` resolves where it is specified;
    /// a percentage takes the line width of each text.
    text_indent: TextIndent,
    text_transform: TextTransform,
    white_space_collapse: WhiteSpaceCollapse,
    text_wrap_mode: TextWrapMode,
    word_break: WordBreak,
    overflow_wrap: OverflowWrap,
    hyphens: SpecifiedHyphens,
    text_wrap_style: SpecifiedTextWrapStyle,
    widows: u16,
    orphans: u16,
    numeric: NumericVariants,
    decorations: TextDecorations,
    /// How the text in this box is cut. Not inherited: only text directly
    /// in the box takes it ([`Inherited::text_child`]).
    truncation: Truncation,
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
        Node::Text(text) if text.dir.is_none() => first_strong_direction(&text.text.literal_text()),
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

/// How a style cuts the text in its box; `None` when it does not say.
/// `text-overflow` needs a box that hides its overflow, as in CSS.
fn own_truncation(style: &ComputedStyle) -> Option<Truncation> {
    if style.overflow.is_none() && style.text_overflow.is_none() && style.line_clamp.is_none() {
        return None;
    }
    Some(Truncation {
        overflowing: style.text_overflow == Some(TextOverflow::Ellipsis)
            && matches!(style.overflow, Some(Overflow::Hidden | Overflow::Clip)),
        max_lines: style.line_clamp.flatten(),
    })
}

impl Inherited {
    /// The child's inherited values after applying its computed style.
    fn child(&self, style: &ComputedStyle) -> Cow<'_, Self> {
        self.child_with(style, None, None, None)
    }

    fn child_with(
        &self,
        style: &ComputedStyle,
        direction: Option<NodeDirection>,
        lang: Option<&str>,
        column_align: Option<SpecifiedTextAlign>,
    ) -> Cow<'_, Self> {
        self.compute_child(
            style,
            direction,
            lang,
            column_align,
            style.position == Some(Position::Absolute),
            own_truncation(style).unwrap_or_default(),
        )
    }

    /// [`child_with`](Self::child_with) for a text node. Text directly in a
    /// box is cut as the box says, unless the text has rules of its own.
    fn text_child(
        &self,
        style: &ComputedStyle,
        direction: NodeDirection,
        lang: Option<&str>,
    ) -> Cow<'_, Self> {
        self.compute_child(
            style,
            Some(direction),
            lang,
            None,
            style.position == Some(Position::Absolute),
            own_truncation(style).unwrap_or(self.truncation),
        )
    }

    fn span(&self, style: &ComputedStyle, lang: Option<&str>) -> Cow<'_, Self> {
        // The paragraph around the span decides where its lines end.
        let truncation = Truncation::default();
        self.compute_child(style, Some(self.dir), lang, None, false, truncation)
    }

    fn compute_child(
        &self,
        style: &ComputedStyle,
        direction: Option<NodeDirection>,
        lang: Option<&str>,
        column_align: Option<SpecifiedTextAlign>,
        reset_decorations: bool,
        truncation: Truncation,
    ) -> Cow<'_, Self> {
        let direction = direction.unwrap_or(NodeDirection {
            auto: false,
            ..self.dir
        });
        let new_lang = lang.filter(|lang| Some(*lang) != self.lang.as_deref());
        let text_align = style.text_align.or(column_align).or(self.text_align);
        if !style.sets_inherited
            && direction == self.dir
            && new_lang.is_none()
            && text_align == self.text_align
            && truncation == self.truncation
        {
            return Cow::Borrowed(self);
        }
        // A value text cannot render is an `INVALID_VALUE` warning
        // (`Styler::check_text_size`); the child keeps the parent's value.
        let font_size = self.child_font_size(style).unwrap_or(self.font_size);
        let line_height = self
            .child_line_height(style, font_size)
            .unwrap_or(self.line_height);
        let color = style
            .color
            .map_or(self.color, |color| color.resolve(self.color));
        let mut decorations = if reset_decorations {
            TextDecorations::default()
        } else {
            self.decorations
        };
        let line_color = style
            .text_decoration_color
            .map_or(color, |line| line.resolve(color));
        // CSS Text 4: the computed value is an absolute length and a
        // percentage of the font size; only `em` resolves here.
        let finite = |value: f32| if value.is_finite() { value } else { 0.0 };
        let (letter_spacing, letter_spacing_percent) = style.letter_spacing.map_or(
            (self.letter_spacing, self.letter_spacing_percent),
            |spacing| {
                (
                    finite(spacing.pt + spacing.em * font_size),
                    finite(spacing.percent),
                )
            },
        );
        let text_indent = style
            .text_indent
            .map_or(self.text_indent, |indent| TextIndent {
                points: finite(indent.pt + indent.em * font_size),
                percent: finite(indent.percent),
            });
        match style.text_decoration_line {
            Some(TextDecorationLine::Underline) => decorations.underline = Some(line_color),
            Some(TextDecorationLine::Overline) => decorations.overline = Some(line_color),
            Some(TextDecorationLine::LineThrough) => decorations.line_through = Some(line_color),
            Some(TextDecorationLine::None) | None => {}
        }
        Cow::Owned(Self {
            cached_text_style: Cell::new(None),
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
            dir: direction,
            font_size,
            line_height,
            text_align,
            color,
            letter_spacing,
            letter_spacing_percent,
            text_indent,
            text_transform: style.text_transform.unwrap_or(self.text_transform),
            white_space_collapse: style
                .white_space_collapse
                .unwrap_or(self.white_space_collapse),
            text_wrap_mode: style.text_wrap_mode.unwrap_or(self.text_wrap_mode),
            word_break: style.word_break.unwrap_or(self.word_break),
            overflow_wrap: style.overflow_wrap.unwrap_or(self.overflow_wrap),
            hyphens: style.hyphens.unwrap_or(self.hyphens),
            text_wrap_style: style.text_wrap_style.unwrap_or(self.text_wrap_style),
            // `widows-0` is invalid CSS; the class parser only accepts counts from 1.
            widows: style.widows.unwrap_or(self.widows).max(1),
            orphans: style.orphans.unwrap_or(self.orphans).max(1),
            // An element's own numeric utilities replace the inherited value.
            numeric: style.numeric.unwrap_or(self.numeric),
            decorations,
            truncation,
            lang: new_lang.map_or_else(|| self.lang.clone(), |lang| Some(Arc::from(lang))),
        })
    }

    /// The font size of a child with the computed style `style`; `Err` with
    /// a size that text cannot render: not finite or above
    /// [`MAX_FONT_SIZE`].
    fn child_font_size(&self, style: &ComputedStyle) -> Result<f32, f32> {
        let Some(size) = style.font_size else {
            return Ok(self.font_size);
        };
        // `%` and `em` in `font-size` refer to the parent's font size.
        let points = size.resolve(self.font_size, self.font_size);
        if points.is_finite() && points <= MAX_FONT_SIZE {
            Ok(points.max(0.0))
        } else {
            Err(points)
        }
    }

    /// The line height of a child with the computed style `style` and the
    /// font size `font_size`; `Err` with a length that resolves to no finite
    /// number of points.
    fn child_line_height(
        &self,
        style: &ComputedStyle,
        font_size: f32,
    ) -> Result<InheritedLineHeight, f32> {
        Ok(match style.line_height {
            None => self.line_height,
            Some(SpecifiedLineHeight::Normal) => InheritedLineHeight::Normal,
            // Parsing bounds a multiplier, so it stays finite at any font size.
            Some(SpecifiedLineHeight::Multiplier(multiplier)) => {
                InheritedLineHeight::Multiplier(multiplier)
            }
            // `%` and `em` in `line-height` refer to the element's own font size.
            Some(SpecifiedLineHeight::Length(length)) => {
                let points = length.resolve(font_size, font_size);
                if !points.is_finite() {
                    return Err(points);
                }
                // Only a `calc()` with a negative part gets here below zero;
                // CSS clamps its result.
                InheritedLineHeight::Points(points.max(0.0))
            }
        })
    }

    fn layout_direction(&self) -> Direction {
        self.dir.layout()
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
                auto: false,
                ..self.dir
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

    /// `letter-spacing` in points at this font size.
    fn letter_spacing(&self) -> f32 {
        let points = self.letter_spacing + self.letter_spacing_percent / 100.0 * self.font_size;
        if points.is_finite() { points } else { 0.0 }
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
            direction: match (self.dir.auto, self.dir.direction) {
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
            letter_spacing: self.letter_spacing(),
            text_indent: self.text_indent,
            white_space_collapse: self.white_space_collapse,
            text_wrap_mode: self.text_wrap_mode,
            word_break: self.word_break,
            overflow_wrap: self.overflow_wrap,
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
            truncation: self.truncation,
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
        class_lists: HashMap::new(),
        styles: StyleBuilder::new(),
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
        truncation: Truncation::default(),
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
        let computed = styler.styles.pools.computed(style);
        let inherited = root.child(computed);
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
        styler.children(&page.children, path, &inherited, &mut nodes)?;
        let mut regions = Vec::new();
        for (slot, node) in page.regions() {
            let mut region_nodes = Vec::new();
            let context = NodeContext::new(0, 1, inherited.layout_direction());
            styler.node_styles(
                node,
                &slot.display_path(index),
                &context,
                &inherited,
                &mut region_nodes,
            )?;
            regions.push(RegionStyle {
                root: styler.styles.node(&inherited, UNSTYLED, false)?,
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
}

impl LocalClassEntry {
    fn resolve(
        &mut self,
        context: &NodeContext,
        styles: &mut StyleBuilder,
    ) -> Result<ComputedId, Error> {
        let index = self.list.context_index(context);
        let cell = &mut self.computed[index];
        if let Some(id) = *cell {
            return Ok(id);
        }
        let id = styles.add_computed(self.list.resolve_at(context, index))?;
        *cell = Some(id);
        Ok(id)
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
    generated_boxes: usize,
}

impl Styler<'_> {
    fn children(
        &mut self,
        children: &[Node],
        parent_path: &dyn Display,
        parent: &Inherited,
        nodes: &mut Vec<NodeStyle>,
    ) -> Result<(), Error> {
        let count = children.len();
        for (index, child) in children.iter().enumerate() {
            let path = &format_args!("{parent_path}.children[{index}]");
            let context = NodeContext::new(index, count, parent.layout_direction());
            self.node_styles(child, path, &context, parent, nodes)?;
        }
        Ok(())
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
                let style = self.node(
                    view.class_name.as_deref(),
                    view.style.as_deref(),
                    &context,
                    parent,
                    path,
                )?;
                let inherited = parent.child_with(
                    self.styles.pools.computed(style),
                    Some(direction),
                    view.lang.as_deref(),
                    None,
                );
                nodes.push(self.styles.node(&inherited, style, false)?);
                self.children(&view.children, path, &inherited, nodes)?;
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
                let mut node = self.styles.node(&inherited, style, true)?;
                let mut inline = Vec::new();
                self.inline_styles(&text.text, path, &inherited, &mut inline)?;
                if !inline.is_empty() {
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
                let inherited = parent.child(self.styles.pools.computed(style));
                nodes.push(self.styles.node(&inherited, style, false)?);
            }
            Node::Table(table) => {
                let direction = parent.resolve_dir(table.dir, || table_auto_direction(table));
                let context = context.with_direction(direction.layout());
                let style = self.node(
                    table.class_name.as_deref(),
                    table.style.as_deref(),
                    &context,
                    parent,
                    path,
                )?;
                // Cells inherit the table's direction, not `auto` itself.
                let inherited = parent.child_with(
                    self.styles.pools.computed(style),
                    Some(NodeDirection {
                        auto: false,
                        ..direction
                    }),
                    table.lang.as_deref(),
                    None,
                );
                let index = nodes.len();
                nodes.push(self.styles.node(&inherited, style, false)?);
                let table_style = self.table(table, path, &inherited, nodes)?;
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
                TextPart::Text(_) | TextPart::Field(_) => None,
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
        let id = self.computed_style(class_name, style, context, path)?;
        self.check_text_size(parent, id, path)?;
        Ok(id)
    }

    /// The computed style of one node from its class list and typed style.
    fn computed_style(
        &mut self,
        class_name: Option<&str>,
        style: Option<&Style>,
        context: &NodeContext,
        path: &dyn Display,
    ) -> Result<ComputedId, Error> {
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
                self.class_lists
                    .insert(name.into(), LocalClassEntry { list, computed });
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
        if let Some(list) = transient {
            let computed = if inline.is_empty() {
                list.resolve_at(context, list.context_index(context))
            } else {
                Arc::new(list.compute(context, &inline))
            };
            return self.styles.add_computed(computed);
        }
        let class = class_name.and_then(|name| self.class_lists.get_mut(name));
        Ok(match (class, inline.is_empty()) {
            (Some(class), true) => class.resolve(context, &mut self.styles)?,
            (Some(class), false) => self
                .styles
                .add_computed(Arc::new(class.list.compute(context, &inline)))?,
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

    /// `INVALID_VALUE` for a font size or line height that the computed
    /// style `style` resolves to below `parent` and text cannot render, as
    /// for other invalid values: the node keeps its parent's value
    /// ([`Inherited::compute_child`]) instead of failing the render.
    fn check_text_size(
        &mut self,
        parent: &Inherited,
        style: ComputedId,
        path: &dyn Display,
    ) -> Result<(), Error> {
        let computed = self.styles.pools.computed(style);
        let font_size = parent.child_font_size(computed);
        let line_height = parent.child_line_height(computed, font_size.unwrap_or(parent.font_size));
        if let Err(points) = font_size {
            let message = format!(
                "font size {points} pt is outside 0 to {MAX_FONT_SIZE} pt; the inherited {} pt applies",
                parent.font_size
            );
            let warning = Warning::new(WarningCode::InvalidValue, message);
            self.report(warning, "font-size", path)?;
        }
        if let Err(points) = line_height {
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
