//! The markers of list items, painted with the first line of their item.

use super::Painter;
use super::shapes::{Bounds, Radii, rounded_path};
use crate::display::{
    ArtifactKind, DisplayItem, Fill, FillRule, FilledPath, LineCap, Mark, StrokedPath,
};
use crate::layout::structure::marker_key;
use crate::layout::tree::{BoxId, BoxKind, ListMark, MarkPlace, MarkShape};
use crate::style::{Direction, Symbol};
use crate::text::Line;

/// The line around a circle, as in browsers.
const CIRCLE_LINE: f32 = 0.75;

/// The first line of a box that markers can be on.
#[derive(Clone, Copy)]
pub(super) struct FirstLine {
    /// `None` without text: the line is just for the marker of the box.
    pub(super) baseline: Option<f32>,
    /// The top of the content.
    pub(super) top: f32,
    /// Where the text starts.
    pub(super) start: f32,
    pub(super) rtl: bool,
}

/// A marker whose line is in a clip, a group or a transform that its item is
/// not in: it is painted after their end.
pub(super) struct PendingMark<'t> {
    mark: &'t ListMark,
    left: f32,
    baseline: f32,
    artifact: Option<ArtifactKind>,
    /// How many scopes the marker is in.
    scopes: usize,
}

impl Painter<'_, '_> {
    /// The markers on the first line of box `id`, whose left edge is at `x`.
    pub(super) fn list_marks(&mut self, id: BoxId, x: f32, first: FirstLine) {
        let tree = self.tree;
        for mark in tree.list_marks.at(id) {
            let item = tree.node(mark.item);
            if !item.visible {
                continue;
            }
            // A repeated header row of a table in the item does not start it.
            let repeated = self.repeated;
            if repeated.is_some_and(|row| tree.path_to(id, mark.item).any(|id| id == row)) {
                continue;
            }
            let own = || first.top + tree.list_marks.own_baseline(id);
            let mut baseline = first.baseline.unwrap_or_else(own);
            let mut scopes = self.scopes.len();
            let (start, rtl) = match mark.place {
                MarkPlace::Outside => {
                    let mut left = x;
                    for inner in tree.path_to(id, mark.item) {
                        let node = tree.node(inner);
                        left -= node.layout.location.x + node.flow.offset.0;
                        // What moves the line leaves the marker where it is.
                        baseline -= node.flow.offset.1;
                        let open = self.scopes.get(..scopes).unwrap_or_default();
                        scopes -= open
                            .iter()
                            .rev()
                            .take_while(|scope| scope.id == inner)
                            .count();
                    }
                    let rtl = item.style.direction == Direction::Rtl;
                    let right = left + item.layout.size.width;
                    (if rtl { right } else { left }, rtl)
                }
                MarkPlace::Inside(_) => (first.start, first.rtl),
            };
            let span = mark.span();
            let left = if rtl {
                start + span.back - span.width
            } else {
                start - span.back
            };
            if scopes < self.scopes.len() {
                self.pending_marks.push(PendingMark {
                    mark,
                    left,
                    baseline,
                    artifact: self.artifact,
                    scopes,
                });
            } else {
                self.list_mark(mark, left, baseline);
            }
        }
    }

    /// Paints the markers that waited for the end of the last scope.
    pub(super) fn draw_pending_marks(&mut self) {
        let open = self.scopes.len();
        while let Some(pending) = self.pending_marks.pop_if(|pending| pending.scopes >= open) {
            let outer = std::mem::replace(&mut self.artifact, pending.artifact);
            self.list_mark(pending.mark, pending.left, pending.baseline);
            self.artifact = outer;
        }
    }

    /// The markers on the first line of text box `id`, or in its place, with
    /// the box at `x` and its content at `content`.
    pub(super) fn text_marks(
        &mut self,
        id: BoxId,
        x: f32,
        line: Option<&Line>,
        content: (f32, f32),
    ) {
        let layout = &self.tree.node(id).layout;
        let width = layout.size.width
            - (layout.border.left + layout.padding.left)
            - (layout.border.right + layout.padding.right);
        let rtl = line.map_or_else(
            || self.tree.node(id).style.direction == Direction::Rtl,
            |line| line.rtl,
        );
        let (left, width) = line.map_or((0.0, width), |line| (line.x, line.width));
        let mut start = content.0 + if rtl { left + width } else { left };
        let mut baseline = line.map(|line| line.baseline);
        // On this page, the placeholders of the text show nothing.
        if line.is_none()
            && let Some(leaf) = self.tree.text(id).filter(|leaf| leaf.fields.is_some())
        {
            let indent = leaf.paragraph.style.text_indent.resolve(width);
            start += if rtl { -indent } else { indent };
            baseline = Some(leaf.empty_baseline());
        }
        let first = FirstLine {
            baseline: baseline.map(|baseline| content.1 + baseline),
            top: content.1,
            start,
            rtl,
        };
        self.list_marks(id, x, first);
    }

    /// The markers of box `id` with the border box `bounds`, which is not a
    /// text.
    pub(super) fn box_marks(&mut self, id: BoxId, bounds: Bounds) {
        let node = self.tree.node(id);
        let layout = &node.layout;
        let top = bounds.y + layout.border.top + layout.padding.top;
        let rtl = node.style.direction == Direction::Rtl;
        let mut left = bounds.x + layout.border.left + layout.padding.left;
        let mut right = bounds.x + bounds.width - layout.border.right - layout.padding.right;
        let baseline = match &node.kind {
            BoxKind::Text(_) => return,
            BoxKind::Field(field) => {
                // A marker inside of the item is beside the field.
                (left, right) = (bounds.x, bounds.x + bounds.width);
                let bottom =
                    bounds.y + bounds.height - layout.border.bottom - layout.padding.bottom;
                field
                    .baseline_in(bottom - top)
                    .map(|baseline| top + baseline)
            }
            BoxKind::Container | BoxKind::Image(_) | BoxKind::Table(_) => None,
        };
        let first = FirstLine {
            baseline,
            top,
            start: if rtl { right } else { left },
            rtl,
        };
        self.list_marks(id, bounds.x, first);
    }

    fn list_mark(&mut self, mark: &ListMark, left: f32, baseline: f32) {
        if self.tagged {
            let content = match (self.artifact, self.tags) {
                (Some(kind), _) => Mark::Artifact(kind),
                (None, Some(tags)) if tags.is_artifact(mark.item) => {
                    Mark::Artifact(ArtifactKind::Layout)
                }
                _ => Mark::Content(marker_key(mark.item)),
            };
            self.push_span(self.items.len(), content);
        }
        let top;
        let width = mark.span().width;
        let bottom;
        match &mark.shape {
            MarkShape::Symbol {
                symbol,
                ascent,
                fill,
                ..
            } => {
                let bounds = Bounds {
                    x: left,
                    y: baseline - ascent / 2.0,
                    width,
                    height: width,
                };
                (top, bottom) = (bounds.y, bounds.y + width);
                self.items.push(symbol_item(*symbol, bounds, *fill));
            }
            MarkShape::Text(leaf) => {
                let Some(line) = leaf.lines.lines.first() else {
                    return;
                };
                top = baseline - line.baseline;
                bottom = top + line.height;
                let painted = leaf.shaped().paragraph.emit_glyph_runs(
                    line,
                    left,
                    baseline,
                    leaf.fill,
                    &mut self.glyphs,
                    &mut self.items,
                );
                if let Err(error) = painted {
                    self.error
                        .get_or_insert_with(|| error.at(self.tree.path(mark.item)));
                }
            }
        }
        if self.tagged
            && let Some(figure) = self.figure(mark.item)
        {
            self.figure_rect(figure, [left, top, left + width, bottom]);
        }
    }
}

fn symbol_item(symbol: Symbol, bounds: Bounds, fill: Fill) -> DisplayItem {
    let radius = match symbol {
        Symbol::Square => 0.0,
        Symbol::Disc | Symbol::Circle => bounds.width / 2.0,
    };
    let path = rounded_path(bounds, &Radii([(radius, radius); 4]));
    if symbol == Symbol::Circle {
        return DisplayItem::Stroke(Box::new(StrokedPath {
            path,
            width: CIRCLE_LINE,
            fill,
            cap: LineCap::Butt,
            dash: None,
        }));
    }
    DisplayItem::Path(Box::new(FilledPath {
        path,
        rule: FillRule::NonZero,
        fill,
    }))
}
