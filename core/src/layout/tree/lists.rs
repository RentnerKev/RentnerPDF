//! The markers of list items: what they show and the line they belong to.
//!
//! As in browsers, a marker is on the first line of text in its item, however
//! deep that is, and the first lines of nested items share theirs. An item
//! without any text has a line of its own for the marker. A marker that is
//! taller than its line moves the text down, and a form field makes room for
//! one beside it.

use std::collections::HashMap;
use std::rc::Rc;

use super::node::{BoxId, BoxKind};
use super::{BoxTree, Builder};
use crate::display::Fill;
use crate::error::Error;
use crate::layout::box_style::{BoxStyle, Dimension};
use crate::layout::paint_style::fill;
use crate::layout::text::{PreparedParagraph, TextLeaf};
use crate::style::{
    Align, Alignment, Direction, ListMarkerId, ListStylePosition, ListStyleType, MarkerContent,
    Symbol, TextStyleId,
};

/// The space that browsers leave between a symbol and the item after it, next
/// to the width of the symbol.
const OUTSIDE_GAP: f32 = 5.25;
/// The space between a symbol and the text after it in the first line, next to
/// the font size.
const INSIDE_GAP: f32 = 0.75;

/// The marker of a list item.
pub(in crate::layout) struct ListMark {
    pub(in crate::layout) item: BoxId,
    /// What the content of the marker was written with.
    pub(in crate::layout) kind: ListStyleType,
    /// Whether the number is decimal because `kind` cannot write it.
    pub(in crate::layout) is_fallback: bool,
    pub(in crate::layout) shape: MarkShape,
    pub(in crate::layout) place: MarkPlace,
    /// Height and baseline of a line with nothing but the marker.
    line: (f32, f32),
}

pub(in crate::layout) enum MarkShape {
    Symbol {
        symbol: Symbol,
        /// The ascent of the font, which the symbol follows.
        ascent: f32,
        font_size: f32,
        fill: Fill,
    },
    /// Shaped and on its line.
    Text(Rc<TextLeaf>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::layout) enum MarkPlace {
    /// In front of the item.
    Outside,
    /// In the first line, this far before the start of its text.
    Inside(f32),
}

/// Where a marker is along the line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::layout) struct MarkSpan {
    /// From the edge that the marker belongs to, against the direction of
    /// the text.
    pub(in crate::layout) back: f32,
    pub(in crate::layout) width: f32,
}

impl ListMark {
    /// The width of the marker without the space around it.
    fn width(&self) -> f32 {
        match &self.shape {
            MarkShape::Symbol { ascent, .. } => ascent / 3.0,
            MarkShape::Text(leaf) => leaf.lines.width,
        }
    }

    /// The space that the marker takes in the first line.
    fn advance(&self) -> f32 {
        match &self.shape {
            MarkShape::Symbol { font_size, .. } => self.width() + font_size + INSIDE_GAP,
            MarkShape::Text(_) => self.width(),
        }
    }

    /// Where the marker is: before the edge of the item or, inside, before
    /// the text of the first line.
    pub(in crate::layout) fn span(&self) -> MarkSpan {
        let is_symbol = matches!(self.shape, MarkShape::Symbol { .. });
        let width = self.width();
        let back = match self.place {
            MarkPlace::Outside if is_symbol => 2.0 * width + OUTSIDE_GAP,
            MarkPlace::Outside => width,
            MarkPlace::Inside(back) => back,
        };
        MarkSpan { back, width }
    }
}

/// The markers of a document, in the order of their items.
#[derive(Default)]
pub(in crate::layout) struct ListMarks {
    marks: Vec<ListMark>,
    /// The boxes with the first lines and the markers there, by box and then
    /// from the outer to the inner item.
    lines: Vec<(BoxId, usize)>,
}

impl ListMarks {
    pub(in crate::layout) fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    /// The baseline of the line that box `id` has just for its marker.
    pub(in crate::layout) fn own_baseline(&self, id: BoxId) -> f32 {
        self.of(id).map_or(0.0, |mark| mark.line.1)
    }

    /// The markers in the first line of box `id`.
    pub(in crate::layout) fn at(&self, id: BoxId) -> impl Iterator<Item = &ListMark> {
        let start = self.lines.partition_point(|(line, _)| *line < id);
        let lines = self.lines.get(start..).unwrap_or_default();
        lines
            .iter()
            .take_while(move |(line, _)| *line == id)
            .filter_map(|&(_, mark)| self.marks.get(mark))
    }

    /// Every marker.
    pub(in crate::layout) fn iter(&self) -> impl Iterator<Item = &ListMark> {
        self.marks.iter()
    }

    /// The marker of item `id`.
    pub(in crate::layout) fn of(&self, id: BoxId) -> Option<&ListMark> {
        let index = self.marks.binary_search_by_key(&id, |mark| mark.item);
        self.marks.get(index.ok()?)
    }
}

impl BoxTree {
    /// The box with the first line of text in `item`, which a marker of the
    /// item is on, or an item in it that has just a marker on its `own`.
    fn first_line(&self, item: BoxId, own: &HashMap<BoxId, f32>) -> Option<BoxId> {
        let mut stack = vec![item];
        while let Some(id) = stack.pop() {
            let node = self.node(id);
            if id != item && (node.is_hidden() || node.is_out_of_flow()) {
                continue;
            }
            let has_line = match &node.kind {
                BoxKind::Text(leaf) => {
                    let leaf = self.text_at(*leaf);
                    // What placeholders show can be empty on one page only.
                    !leaf.shaped().paragraph.text.is_empty()
                        || leaf.fields.is_some()
                        || own.contains_key(&id)
                }
                BoxKind::Field(field) => field.baseline.is_some(),
                BoxKind::Container | BoxKind::Image(_) | BoxKind::Table(_) => own.contains_key(&id),
            };
            if has_line {
                return Some(id);
            }
            stack.extend(node.children.iter().rev());
        }
        None
    }

    /// The marker of the item that box `id` stands for. The item of a text in
    /// columns is the box around the one with the text.
    pub(in crate::layout) fn list_mark(&self, id: BoxId) -> Option<&ListMark> {
        if self.list_marks.is_empty() {
            return None;
        }
        self.list_marks.of(id).or_else(|| {
            let node = self.node(id);
            let is_inner = node.generated() == Some("");
            self.list_marks.of(node.parent.filter(|_| is_inner)?)
        })
    }

    /// Whether nothing in the flow is before box `id` in its `parent`.
    fn is_first(&self, id: BoxId, parent: BoxId) -> bool {
        self.in_flow(parent).next() == Some(id)
    }

    /// Whether nothing in the flow is in box `id`.
    fn is_blank(&self, id: BoxId) -> bool {
        self.in_flow(id).next().is_none()
    }

    fn in_flow(&self, parent: BoxId) -> impl Iterator<Item = BoxId> {
        let children = self.node(parent).children.iter().copied();
        children.filter(|&child| {
            let node = self.node(child);
            !node.is_hidden() && !node.is_out_of_flow()
        })
    }

    /// Box `id` and the boxes around it that are in box `outer`.
    pub(in crate::layout) fn path_to(
        &self,
        id: BoxId,
        outer: BoxId,
    ) -> impl Iterator<Item = BoxId> {
        let next = |id: &BoxId| self.node(*id).parent;
        std::iter::successors(Some(id), next).take_while(move |&id| id != outer)
    }
}

/// The length of an edge without the part that depends on the width.
fn points(dimension: Dimension) -> f32 {
    dimension.resolve(Some(0.0)).unwrap_or(0.0)
}

/// Border and padding above and below the content.
fn edges(style: &BoxStyle) -> f32 {
    [
        style.border.top,
        style.padding.top,
        style.padding.bottom,
        style.border.bottom,
    ]
    .map(points)
    .iter()
    .sum()
}

/// Adds `points` to an edge.
fn widen(edge: &mut Dimension, points: f32) {
    *edge = match *edge {
        Dimension::Length {
            points: own,
            fraction,
        } => Dimension::Length {
            points: own + points,
            fraction,
        },
        _ => Dimension::points(points),
    };
}

impl Builder<'_> {
    /// Adds the marker of item `item`, whose place needs the shaped texts.
    pub(super) fn list_mark(
        &mut self,
        item: BoxId,
        marker: ListMarkerId,
        lang: Option<&str>,
    ) -> Result<(), Error> {
        let marker = self.pools.marker(marker);
        let paragraph = self.prepared_paragraph(marker.text, lang);
        let font_size = paragraph.style.font_size;
        // A font size of zero draws nothing.
        if font_size.is_nan() || font_size <= 0.0 {
            return Ok(());
        }
        let line = self.empty_line(&paragraph);
        let (ascent, _) = self.ascent_and_descent(&paragraph);
        let shape = match &marker.content {
            MarkerContent::Symbol(symbol) => MarkShape::Symbol {
                symbol: *symbol,
                ascent: ascent * font_size,
                font_size,
                fill: fill(self.pools.text(marker.text).color),
            },
            MarkerContent::Text(text) => {
                let leaf = self.mark_text(marker.text, text, lang);
                MarkShape::Text(leaf.map_err(|error| error.at(self.tree.path(item)))?)
            }
        };
        self.tree.list_marks.marks.push(ListMark {
            item,
            kind: marker.kind.clone(),
            is_fallback: marker.is_fallback,
            shape,
            place: match marker.position {
                ListStylePosition::Outside => MarkPlace::Outside,
                ListStylePosition::Inside => MarkPlace::Inside(0.0),
            },
            line,
        });
        Ok(())
    }

    /// Ascent and descent of the font of `paragraph`, in font sizes.
    fn ascent_and_descent(&self, paragraph: &PreparedParagraph) -> (f32, f32) {
        let face = paragraph
            .chain
            .primary()
            .and_then(|primary| self.fonts.face(primary.id));
        face.map_or((0.8, 0.2), |face| (face.ascent, face.descent))
    }

    /// Height and baseline of a line of `paragraph` in its own font.
    fn empty_line(&self, paragraph: &PreparedParagraph) -> (f32, f32) {
        let font_size = paragraph.style.font_size;
        let height = paragraph.style.line_height.resolve(font_size);
        let (ascent, descent) = self.ascent_and_descent(paragraph);
        (height, (height + (ascent - descent) * font_size) / 2.0)
    }

    /// The text of a marker on its line. Lists often have the same ones.
    fn mark_text(
        &mut self,
        style: TextStyleId,
        text: &str,
        lang: Option<&str>,
    ) -> Result<Rc<TextLeaf>, Error> {
        let mut leaf = self.text_leaf(style, lang);
        let key = (leaf.shape_style(), Box::from(text));
        if let Some(leaf) = self.mark_texts.get(&key) {
            return Ok(Rc::clone(leaf));
        }
        let shaped = leaf.shape(&mut self.typesetter, text)?;
        leaf.apply(shaped);
        leaf.set_width(f32::INFINITY);
        let leaf = Rc::new(leaf);
        self.mark_texts.insert(key, Rc::clone(&leaf));
        Ok(leaf)
    }

    /// Finds the line of every marker and makes room for those in one.
    pub(super) fn place_list_marks(&mut self) {
        let mut list_marks = std::mem::take(&mut self.tree.list_marks);
        // The items with a line just for markers, and the baselines there.
        let mut own_lines = HashMap::new();
        // Inner items first: the outer ones share their lines.
        for (index, mark) in list_marks.marks.iter_mut().enumerate().rev() {
            let is_inside = mark.place != MarkPlace::Outside;
            let line = self.tree.first_line(mark.item, &own_lines);
            // A form field has no line that could start later.
            let line = line.filter(|line| {
                !is_inside || own_lines.contains_key(line) || self.tree.text(*line).is_some()
            });
            if let Some(line) = line {
                let own = own_lines.get(&line).copied();
                self.make_room(mark, line, own);
                if is_inside
                    && own.is_none()
                    && let Some(leaf) = self.tree.text_mut(line)
                {
                    leaf.indent(mark.advance(), mark.line.0 - mark.line.1);
                }
                self.keep_line(mark, line);
            } else {
                let is_blank = self.tree.is_blank(mark.item);
                if is_blank || !is_inside {
                    self.leave_line(mark.item, mark.line.0, is_blank);
                } else {
                    // The marker has the first line, above the content.
                    let style = Rc::make_mut(&mut self.tree.node_mut(mark.item).style);
                    widen(&mut style.padding.top, mark.line.0);
                    mark.line.1 -= mark.line.0;
                }
                if is_blank || is_inside {
                    own_lines.insert(mark.item, mark.line.1);
                }
            }
            let line = line.unwrap_or(mark.item);
            if is_inside {
                self.push_field(line, mark.advance());
            }
            list_marks.lines.push((line, index));
        }
        list_marks.lines.sort_unstable();
        let ListMarks { marks, lines } = &mut list_marks;
        for line in lines.chunk_by(|a, b| a.0 == b.0) {
            let inside = |&&(_, index): &&(BoxId, usize)| {
                marks
                    .get(index)
                    .is_some_and(|mark| mark.place != MarkPlace::Outside)
            };
            let inside: Vec<_> = line.iter().filter(inside).map(|line| line.1).collect();
            // The start of the text or field, or of a line without any.
            let is_field = |id| matches!(self.tree.node(id).kind, BoxKind::Field(_));
            let mut back = match line.first() {
                Some((id, _)) if own_lines.contains_key(id) && !is_field(*id) => {
                    let advances = inside.iter().filter_map(|&index| marks.get(index));
                    -advances.map(ListMark::advance).sum::<f32>()
                }
                _ => 0.0,
            };
            for index in inside.into_iter().rev() {
                if let Some(mark) = marks.get_mut(index) {
                    back += mark.advance();
                    mark.place = MarkPlace::Inside(back);
                }
            }
        }
        self.tree.list_marks = list_marks;
    }

    /// Moves the first line of the item down where the marker is taller, so
    /// that it stays in its item.
    fn make_room(&mut self, mark: &ListMark, line: BoxId, own: Option<f32>) {
        let tree = &self.tree;
        let node = tree.node(line);
        let baseline = match (own, &node.kind) {
            (Some(own), _) => own,
            (None, BoxKind::Text(leaf)) => self.empty_line(&tree.text_at(*leaf).paragraph).1,
            (None, BoxKind::Field(field)) => {
                let height = match node.style.size.height {
                    Dimension::Length {
                        points: height,
                        fraction: 0.0,
                    } => height - edges(&node.style),
                    _ => field.height,
                };
                field.baseline_in(height).unwrap_or(0.0)
            }
            (None, _) => 0.0,
        };
        let mut room = baseline;
        let mut moved = line;
        // The space over the line in the outermost box in the item. Boxes
        // before the line leave more than enough.
        while moved != mark.item {
            let node = tree.node(moved);
            room += points(node.style.border.top) + points(node.style.padding.top);
            let Some(parent) = node.parent.filter(|&parent| parent != mark.item) else {
                break;
            };
            // So does a place in the middle of a row.
            let is_at_top = matches!(
                node.style.align(&tree.node(parent).style),
                Align::Stretch | Align::At(Alignment::Start | Alignment::BoxStart)
            );
            if !is_at_top || !tree.is_first(moved, parent) {
                return;
            }
            moved = parent;
        }
        let missing = mark.line.1 - room;
        if missing <= 0.01 {
            return;
        }
        let is_first = moved == mark.item || tree.is_first(moved, mark.item);
        let target = if is_first { mark.item } else { moved };
        let style = Rc::make_mut(&mut self.tree.node_mut(target).style);
        let space = if is_first {
            &mut style.padding.top
        } else {
            &mut style.margin.top
        };
        widen(space, missing);
    }

    /// Leaves the first line of text box `line` to `mark` on pages where the
    /// placeholders of the text are empty.
    fn keep_line(&mut self, mark: &ListMark, line: BoxId) {
        let Some(leaf) = self.tree.text(line).filter(|leaf| leaf.fields.is_some()) else {
            return;
        };
        let (height, baseline) = self.empty_line(&leaf.paragraph);
        let below = match mark.place {
            MarkPlace::Outside => height - baseline,
            MarkPlace::Inside(_) => (height - baseline).max(mark.line.0 - mark.line.1),
        };
        self.leave_line(line, baseline + below, true);
    }

    /// Moves form field `id` aside for a marker of the width `advance` in its
    /// line: only the value can be in the field.
    fn push_field(&mut self, id: BoxId, advance: f32) {
        let node = self.tree.node_mut(id);
        if !matches!(node.kind, BoxKind::Field(_)) {
            return;
        }
        let style = Rc::make_mut(&mut node.style);
        let start = match style.direction {
            Direction::Ltr => &mut style.margin.left,
            Direction::Rtl => &mut style.margin.right,
        };
        widen(start, advance);
    }

    /// Makes box `id`, which has no text, at least as tall as a line of the
    /// height `line`. A height of its own wins if it `is_blank`.
    fn leave_line(&mut self, id: BoxId, line: f32, is_blank: bool) {
        let node = self.tree.node_mut(id);
        let style = &node.style;
        // A share of the height around the item can be nothing.
        let fixed = |dimension| match dimension {
            Dimension::Length {
                points,
                fraction: 0.0,
            } => Some(points),
            _ => None,
        };
        if is_blank && fixed(style.size.height).is_some() {
            return;
        }
        let mut height = line + edges(style);
        if is_blank && let Some(most) = fixed(style.max_size.height) {
            height = height.min(most);
        }
        let height = Dimension::points(height);
        let is_auto = style.size.height == Dimension::Auto;
        match style.min_size.height {
            Dimension::Length { fraction, .. } if fraction != 0.0 => {
                // The share stays, for where it is more than the line.
                if is_blank && is_auto {
                    Rc::make_mut(&mut node.style).size.height = height;
                }
            }
            least if points(least) < points(height) => {
                Rc::make_mut(&mut node.style).min_size.height = height;
            }
            _ => {}
        }
    }
}
