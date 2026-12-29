//! The values a node takes from its parents.

use std::borrow::Cow;
use std::cell::Cell;
use std::sync::Arc;

use super::pools::TextStyleId;
use super::{LineHeight, TextStyle};
use crate::ir::{Dir, FontSynthesis, Node, OverflowWrap, RowChild, TableChild, WordBreak};
use crate::style::color::Rgba;
use crate::style::computed::ComputedStyle;
use crate::style::decl::{
    Direction, FontStyle as SpecifiedFontStyle, Hyphens as SpecifiedHyphens, LengthOrAuto,
    LineHeight as SpecifiedLineHeight, Overflow, Position, TextAlign as SpecifiedTextAlign,
    TextDecorationLine, TextDecorationStyle, TextOverflow, TextTransform,
    TextWrapStyle as SpecifiedTextWrapStyle,
};
use crate::style::list::{InheritedList, MarkerStyle};
use crate::style::text_decoration::{DecorationFont, TextDecoration, TextDecorations};
use crate::style::units::Length;
use crate::text::{
    FontStyle, FontVariation, Hyphens, MAX_FONT_SIZE, NumericSpacing, NumericVariants,
    ParagraphStyle, TextAlign, TextDirection, TextIndent, TextWrapMode, TextWrapStyle, Truncation,
    WhiteSpaceCollapse, first_strong_direction,
};

/// Tailwind's preflight sets `line-height: 1.5` on the root element.
pub(super) const ROOT_LINE_HEIGHT: f32 = 1.5;

/// The thinnest line at a text, in points. CSS makes it one device pixel,
/// which paper has not.
const HAIRLINE: f32 = 0.25;

/// CSS initial values of `widows` and `orphans`.
pub(super) const DEFAULT_WIDOWS: u16 = 2;
pub(super) const DEFAULT_ORPHANS: u16 = 2;

/// Inherited properties as CSS computes them: a unitless line height
/// inherits as a multiplier, a length as an absolute value.
#[derive(Debug, Clone)]
pub(super) struct Inherited {
    /// Set when text first uses these effective properties.
    pub(super) cached_text_style: Cell<Option<TextStyleId>>,
    pub(super) font_family: Option<Arc<[Box<str>]>>,
    pub(super) font_weight: u16,
    pub(super) font_style: SpecifiedFontStyle,
    pub(super) font_synthesis: FontSynthesis,
    /// `font-stretch` percentage.
    pub(super) font_stretch: f32,
    /// `font-variation-settings`; `None` is `normal`.
    pub(super) font_variations: Option<Arc<[FontVariation]>>,
    /// The direction an ancestor's (or the node's own) `dir` set; `None`
    /// without any `dir`, where layout runs left to right and every line of
    /// text detects its own direction. `auto` when the node's own `dir` is
    /// `auto`: a text node then detects its direction per line.
    pub(super) dir: NodeDirection,
    pub(super) font_size: f32,
    pub(super) line_height: InheritedLineHeight,
    pub(super) text_align: Option<SpecifiedTextAlign>,
    pub(super) color: Rgba,
    /// The absolute part of `letter-spacing` in points: `em` resolves where
    /// it is specified.
    pub(super) letter_spacing: f32,
    /// The percentage part of `letter-spacing`: it inherits as a
    /// percentage and resolves against each text's own font size.
    pub(super) letter_spacing_percent: f32,
    /// As with `letter-spacing`, only `em` resolves where it is specified;
    /// a percentage takes the line width of each text.
    pub(super) text_indent: TextIndent,
    pub(super) text_transform: TextTransform,
    pub(super) white_space_collapse: WhiteSpaceCollapse,
    pub(super) text_wrap_mode: TextWrapMode,
    pub(super) word_break: WordBreak,
    pub(super) overflow_wrap: OverflowWrap,
    pub(super) hyphens: SpecifiedHyphens,
    pub(super) text_wrap_style: SpecifiedTextWrapStyle,
    pub(super) widows: u16,
    pub(super) orphans: u16,
    pub(super) numeric: NumericVariants,
    pub(super) decorations: TextDecorations,
    /// `text-underline-offset` with the font size resolved; a percentage
    /// takes that of each element with an underline.
    pub(super) underline_offset: Option<Length>,
    pub(super) visible: bool,
    /// How the text in this box is cut. Not inherited: only text directly
    /// in the box takes it ([`Inherited::text_child`]).
    pub(super) truncation: Truncation,
    /// The markers of list items; `None` for items without one.
    pub(super) list: Option<Arc<InheritedList>>,
    /// Whether the node has columns or is in one.
    pub(super) columns: ColumnRole,
    /// `lang` of the nearest node that sets one, or the document's; only
    /// checked against `hyphens: auto` here (layout passes it on itself).
    pub(super) lang: Option<Arc<str>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum InheritedLineHeight {
    Normal,
    Multiplier(f32),
    Points(f32),
}

/// What a node has to do with the columns of a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColumnRole {
    /// Neither has columns nor is in one.
    Outside,
    /// The content of the node flows in columns.
    Container,
    /// In a column of a box around the node, where a node has none of its own.
    Inside,
}

impl ColumnRole {
    /// The role of a child whose content never flows in columns.
    pub(super) fn child(self) -> Self {
        match self {
            Self::Outside => Self::Outside,
            Self::Container | Self::Inside => Self::Inside,
        }
    }

    /// The role of a child with the computed style `style`.
    fn styled_child(self, style: &ComputedStyle) -> Self {
        match self.child() {
            Self::Outside if style.block_columns().is_some() => Self::Container,
            role => role,
        }
    }
}

/// A node's direction from its own or an ancestor's `dir`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct NodeDirection {
    /// `None` without any `dir`.
    pub(super) direction: Option<Direction>,
    /// Whether the node's own `dir` is `auto`.
    pub(super) auto: bool,
}

impl NodeDirection {
    pub(super) fn layout(self) -> Direction {
        self.direction.unwrap_or_default()
    }
}

/// The direction of the first strong character in the text of `nodes`
/// (HTML's `dir="auto"` on a container): text nodes in document order,
/// skipping subtrees with a `dir` of their own.
pub(super) fn auto_direction(nodes: &[Node]) -> Option<TextDirection> {
    nodes.iter().find_map(|node| match node {
        Node::Text(text) if text.dir.is_none() => first_strong_direction(&text.text.literal_text()),
        Node::View(view) if view.dir.is_none() => auto_direction(&view.children),
        Node::Table(table) if table.dir.is_none() => table_auto_direction(table),
        Node::Text(_) | Node::View(_) | Node::Table(_) | Node::Image(_) | Node::Svg(_) => None,
    })
}

/// [`auto_direction`] of an element table's cells; the cells of a data
/// table are not read.
pub(super) fn table_auto_direction(table: &crate::ir::TableNode) -> Option<TextDirection> {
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

/// The font size and line height that a style resolves to; `Err` with those
/// that text cannot render.
pub(super) struct TextSizes {
    pub(super) font_size: Result<f32, f32>,
    pub(super) line_height: Result<InheritedLineHeight, f32>,
}

impl TextSizes {
    /// Those of a child of `parent` with `style`.
    pub(super) fn of(style: &ComputedStyle, parent: &Inherited) -> Self {
        let font_size = parent.child_font_size(style);
        let used = font_size.unwrap_or(parent.font_size);
        Self {
            font_size,
            line_height: parent.child_line_height(style, used),
        }
    }
}

impl Inherited {
    /// The inherited values of a child whose content never flows in columns
    /// after applying its computed style.
    pub(super) fn child(&self, style: &ComputedStyle) -> Cow<'_, Self> {
        self.table_child(style, None, None)
    }

    /// [`child`](Self::child) for a table.
    pub(super) fn table_child(
        &self,
        style: &ComputedStyle,
        direction: Option<NodeDirection>,
        lang: Option<&str>,
    ) -> Cow<'_, Self> {
        self.compute_child(
            style,
            direction,
            lang,
            None,
            style.position == Some(Position::Absolute),
            own_truncation(style).unwrap_or_default(),
            self.columns.child(),
        )
    }

    pub(super) fn child_with(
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
            self.columns.styled_child(style),
        )
    }

    /// [`child_with`](Self::child_with) for a text node. Text directly in a
    /// box is cut as the box says, unless the text has rules of its own.
    pub(super) fn text_child(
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
            self.columns.styled_child(style),
        )
    }

    pub(super) fn span(&self, style: &ComputedStyle, lang: Option<&str>) -> Cow<'_, Self> {
        // The paragraph around the span decides where its lines end.
        let truncation = Truncation::default();
        self.compute_child(
            style,
            Some(self.dir),
            lang,
            None,
            false,
            truncation,
            self.columns,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_child(
        &self,
        style: &ComputedStyle,
        direction: Option<NodeDirection>,
        lang: Option<&str>,
        column_align: Option<SpecifiedTextAlign>,
        reset_decorations: bool,
        truncation: Truncation,
        columns: ColumnRole,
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
            && columns == self.columns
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
            self.decorations.clone()
        };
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
        let underline_offset = match style.text_underline_offset {
            Some(LengthOrAuto::Length(offset)) => Some(Length {
                pt: finite(offset.pt + offset.em * font_size),
                em: 0.0,
                percent: finite(offset.percent),
            }),
            Some(LengthOrAuto::Auto) => None,
            None => self.underline_offset,
        };
        let font_family = style
            .font_family
            .clone()
            .or_else(|| self.font_family.clone());
        let font_weight = style.font_weight.unwrap_or(self.font_weight);
        let font_style = style.font_style.unwrap_or(self.font_style);
        let font_stretch = style.font_stretch.unwrap_or(self.font_stretch);
        let font_variations = style
            .font_variation_settings
            .clone()
            .or_else(|| self.font_variations.clone());
        if let Some(Some(line)) = style.text_decoration_line {
            let length = |length: Length| finite(length.resolve(font_size, font_size));
            let mut decoration = TextDecoration {
                line,
                color: style
                    .text_decoration_color
                    .map_or(color, |line| line.resolve(color)),
                style: style
                    .text_decoration_style
                    .unwrap_or(TextDecorationStyle::Solid),
                thickness: match style.text_decoration_thickness {
                    Some(LengthOrAuto::Length(thickness)) => Some(length(thickness).max(HAIRLINE)),
                    Some(LengthOrAuto::Auto) | None => None,
                },
                offset: underline_offset
                    .filter(|_| line == TextDecorationLine::Underline)
                    .map(length),
                font: None,
            };
            if decoration.takes_font() {
                decoration.font = Some(DecorationFont {
                    size: font_size,
                    families: font_family.clone(),
                    weight: font_weight,
                    style: text_font_style(font_style),
                    stretch: font_stretch,
                    variations: font_variations.clone(),
                });
            }
            decorations = decorations.with(decoration);
        }
        Cow::Owned(Self {
            cached_text_style: Cell::new(None),
            font_family,
            font_weight,
            font_style,
            font_synthesis: style.font_synthesis.unwrap_or(self.font_synthesis),
            font_stretch,
            font_variations,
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
            underline_offset,
            visible: style.visible.unwrap_or(self.visible),
            truncation,
            list: match &style.list {
                Some(own) => Some(Arc::new(InheritedList::child(self.list.as_deref(), own))),
                None => self.list.clone(),
            },
            columns,
            lang: new_lang.map_or_else(|| self.lang.clone(), |lang| Some(Arc::from(lang))),
        })
    }

    /// The values for the items of a list with the style `style`, whose
    /// inherited values these are: the markers of a list around it end here.
    pub(super) fn into_list(mut self, style: &ComputedStyle) -> Self {
        if let Some(outer) = &self.list {
            let own = style.list.as_deref();
            let list = InheritedList {
                kind: own.and_then(|own| own.kind.clone()).unwrap_or_default(),
                position: own.and_then(|own| own.position).unwrap_or_default(),
                marker: outer.marker.clone(),
            };
            self.list = Some(Arc::new(list));
        }
        self
    }

    /// The values for the marker of an item with these ones. They are those
    /// that browsers set on every marker, below what `marker:*` classes set.
    pub(super) fn list_marker(&self) -> Self {
        let marker = self.list.as_ref().and_then(|list| list.marker.as_ref());
        let own = marker.map(MarkerStyle::text).unwrap_or_default();
        let mut text = self.span(&own, None).into_owned();
        text.cached_text_style = Cell::new(None);
        if own.numeric.is_none() {
            text.numeric = NumericVariants {
                spacing: NumericSpacing::Tabular,
                ..NumericVariants::default()
            };
        }
        text.dir = NodeDirection {
            direction: Some(self.layout_direction()),
            auto: false,
        };
        text.text_align = None;
        text.text_indent = TextIndent::default();
        text.text_transform = TextTransform::None;
        text.white_space_collapse = WhiteSpaceCollapse::Preserve;
        text.text_wrap_mode = TextWrapMode::NoWrap;
        text.text_wrap_style = SpecifiedTextWrapStyle::Auto;
        text.hyphens = SpecifiedHyphens::None;
        text.decorations = TextDecorations::default();
        text
    }

    /// The font size of a child with the computed style `style`; `Err` with
    /// a size that text cannot render: not finite or above
    /// [`MAX_FONT_SIZE`].
    pub(super) fn child_font_size(&self, style: &ComputedStyle) -> Result<f32, f32> {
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
    pub(super) fn child_line_height(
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

    pub(super) fn layout_direction(&self) -> Direction {
        self.dir.layout()
    }

    /// The direction of a node with the `dir` attribute `dir`, and whether
    /// it is `auto`. `content` gives the direction of the node's first strong
    /// character for `auto`; without one, `auto` is left to right, as in
    /// HTML.
    pub(super) fn resolve_dir(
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
    pub(super) fn letter_spacing(&self) -> f32 {
        let points = self.letter_spacing + self.letter_spacing_percent / 100.0 * self.font_size;
        if points.is_finite() { points } else { 0.0 }
    }

    pub(super) fn text_style(&self) -> TextStyle {
        let paragraph = ParagraphStyle {
            font_family: self
                .font_family
                .iter()
                .flat_map(|families| families.iter())
                .map(|family| family.to_string())
                .collect(),
            font_weight: self.font_weight,
            font_style: text_font_style(self.font_style),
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
            decorations: self.decorations.clone(),
            truncation: self.truncation,
        }
    }
}

fn text_font_style(style: SpecifiedFontStyle) -> FontStyle {
    match style {
        SpecifiedFontStyle::Normal => FontStyle::Normal,
        SpecifiedFontStyle::Italic => FontStyle::Italic,
    }
}
