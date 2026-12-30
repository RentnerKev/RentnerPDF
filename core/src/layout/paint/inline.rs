//! The spans of a line of inline text: their backgrounds, glyphs and
//! decoration lines. A span with an opacity below 1 is painted as a group on
//! every line, at its place in the source order.

use std::ops::Range;

use super::shapes::{Bounds, Radii};
use super::text_lines::Layer;
use super::{Painter, gradient};
use crate::display::{ArtifactKind, DisplayItem, Mark};
use crate::error::Error;
use crate::layout::inline::{InlineBackground, InlineContent, InlinePart};
use crate::layout::structure::inline_key;
use crate::layout::tree::BoxId;
use crate::text::{Line, LineFragment, Run, ShapedParagraph, SpanEdge};

/// A line of a paragraph at its place on the page.
pub(super) struct InlineLine<'a> {
    pub(super) id: BoxId,
    pub(super) inline: &'a InlineContent,
    pub(super) paragraph: &'a ShapedParagraph,
    /// All lines of the paragraph.
    pub(super) lines: &'a [Line],
    pub(super) line: &'a Line,
    /// The place of `line` in `lines`.
    pub(super) index: usize,
    /// The left edge of the paragraph's content.
    pub(super) x: f32,
    pub(super) baseline: f32,
    /// The ends of the spans with a box; empty without such spans.
    pub(super) edges: &'a [SpanEdge],
}

/// A fragment of a line with its run and the inline part it belongs to.
#[derive(Clone, Copy)]
pub(super) struct InlinePiece<'a> {
    /// Its place on the line, from left to right.
    pub(super) index: usize,
    pub(super) fragment: &'a LineFragment,
    pub(super) run: &'a Run,
    pub(super) part: InlinePart,
}

impl InlineLine<'_> {
    /// The left edge of `fragment` on the page.
    pub(super) fn left(&self, fragment: &LineFragment) -> f32 {
        self.x + self.line.x + fragment.x
    }

    /// The inline part that `fragment` belongs to.
    pub(super) fn part(&self, fragment: &LineFragment) -> Option<InlinePart> {
        let run = self.paragraph.runs.get(fragment.run)?;
        self.inline.part(run.inline()?)
    }

    /// The ends of spans with a box in `fragment`.
    pub(super) fn edges(&self, fragment: &LineFragment) -> &[SpanEdge] {
        if self.edges.is_empty() {
            return &[];
        }
        let clusters = self.paragraph.clusters.get(fragment.clusters.clone());
        let (Some(first), Some(last)) = (
            clusters.and_then(<[_]>::first),
            clusters.and_then(<[_]>::last),
        ) else {
            return &[];
        };
        let index = |offset| self.edges.partition_point(|edge| edge.offset < offset);
        &self.edges[index(first.text().start)..index(last.text().end)]
    }

    /// How far the box of `span` starts and ends inside of `fragment`, a part
    /// of it: what is outside belongs to the spans around it. `None` is for
    /// the text itself.
    pub(super) fn insets(&self, fragment: &LineFragment, span: Option<usize>) -> (f32, f32) {
        let (mut left, mut right) = (0.0, 0.0);
        for edge in self.edges(fragment) {
            let Some(frame) = self.inline.styles[edge.span].frame.as_deref() else {
                continue;
            };
            // A span comes after those around it.
            let space = match span {
                Some(span) if edge.span > span => continue,
                Some(span) if edge.span == span => frame.outside(edge.is_right),
                _ => frame.space(edge.is_right),
            };
            if edge.is_right {
                right += space;
            } else {
                left += space;
            }
        }
        (left, right)
    }

    /// The space of boxes before the leftmost and after the rightmost glyph of
    /// `fragment`.
    fn outer_space(&self, fragment: &LineFragment) -> (f32, f32) {
        let (mut left, mut right) = (0.0, 0.0);
        let clusters = &self.paragraph.clusters[fragment.clusters.clone()];
        let is_rtl = self.paragraph.runs[fragment.run].is_rtl();
        for edge in self.edges(fragment) {
            let Some(frame) = self.inline.styles[edge.span].frame.as_deref() else {
                continue;
            };
            let end = if edge.is_right == is_rtl {
                clusters.first()
            } else {
                clusters.last()
            };
            if end.is_some_and(|cluster| cluster.text().contains(&edge.offset)) {
                let space = if edge.is_right { &mut right } else { &mut left };
                *space += frame.space(edge.is_right);
            }
        }
        (left, right)
    }

    /// The left edge and the width of `fragment` without what is outside of
    /// `span` or of the text; see [`Self::insets`].
    pub(super) fn extent(&self, fragment: &LineFragment, span: Option<usize>) -> (f32, f32) {
        let (left, right) = self.insets(fragment, span);
        (self.left(fragment) + left, fragment.width - left - right)
    }

    /// Whether `fragment` has the left or the right end of the box of `span`.
    pub(super) fn has_end(&self, fragment: &LineFragment, span: usize, is_right: bool) -> bool {
        self.edges(fragment)
            .iter()
            .any(|edge| edge.span == span && edge.is_right == is_right)
    }

    /// Which of the `fragments` of `span` on a line, in visual order, are in
    /// its box: white space at its ends is outside.
    pub(super) fn in_box(&self, fragments: &[&LineFragment], span: usize) -> Range<usize> {
        let all = 0..fragments.len();
        if self.edges.is_empty() {
            return all;
        }
        let has_end = |is_right| move |other: &&LineFragment| self.has_end(other, span, is_right);
        let start = fragments.iter().position(has_end(false));
        let end = fragments.iter().rposition(has_end(true));
        let found = start.unwrap_or(0)..end.map_or(all.end, |last| last + 1);
        if found.is_empty() { all } else { found }
    }

    /// The fragments of `line` in the box of `span`, in visual order.
    fn fragments<'a>(&self, line: &'a Line, span: usize) -> Vec<&'a LineFragment> {
        let is_inside = |fragment: &&LineFragment| {
            self.part(fragment).is_some_and(|part| {
                let backgrounds = &self.inline.styles[part.style].backgrounds;
                backgrounds
                    .iter()
                    .any(|background| background.owner == span)
            })
        };
        let mut fragments: Vec<_> = line.fragments.iter().filter(is_inside).collect();
        let in_box = self.in_box(&fragments, span);
        fragments.truncate(in_box.end);
        fragments.drain(..in_box.start);
        fragments
    }

    /// The width of the box of `span` on `line`, or `None` if it is not
    /// there.
    fn width_on(&self, line: &Line, span: usize) -> Option<f32> {
        let fragments = self.fragments(line, span);
        let width = |fragment: &&LineFragment| self.extent(fragment, Some(span)).1;
        // An empty line can be in the middle of it.
        (!fragments.is_empty() || line.fragments.is_empty())
            .then(|| fragments.iter().map(width).sum())
    }

    /// The left edge of `span` on this line and its width there, with
    /// `fragment`, a part of it, at its place.
    fn extent_on_line(&self, fragment: &LineFragment, span: usize) -> (f32, f32) {
        let (left, _) = self.extent(fragment, Some(span));
        let (mut before, mut width) = (0.0, 0.0);
        for other in self.fragments(self.line, span) {
            if std::ptr::eq(other, fragment) {
                before = width;
            }
            width += self.extent(other, Some(span)).1;
        }
        (left - before, width)
    }
}

/// The widths of the box of a span on its lines.
pub(super) struct SpanLines {
    /// The index of the first of them.
    first: usize,
    /// For each line, the width on those before it.
    before: Vec<f32>,
    /// The width on all of them.
    whole: f32,
}

impl SpanLines {
    /// Those of `span`, which is on `line` and on lines next to it.
    fn new(line: &InlineLine<'_>, span: usize) -> Self {
        let width = |index: usize| line.width_on(line.lines.get(index)?, span);
        let first = (0..line.index)
            .rev()
            .take_while(|&index| width(index).is_some())
            .last()
            .unwrap_or(line.index);
        let (mut before, mut whole) = (Vec::new(), 0.0);
        for width in (first..).map_while(width) {
            before.push(whole);
            whole += width;
        }
        Self {
            first,
            before,
            whole,
        }
    }
}

impl Painter<'_, '_> {
    pub(super) fn layout_mark(&self) -> Mark {
        Mark::Artifact(self.artifact.unwrap_or(ArtifactKind::Layout))
    }

    /// The left edge and the width of the box of `span` if all of its lines
    /// were next to each other. On this line it starts at `left` and is
    /// `width` wide.
    pub(super) fn span_extent(
        &mut self,
        line: &InlineLine<'_>,
        span: usize,
        left: f32,
        width: f32,
    ) -> (f32, f32) {
        let lines = self
            .span_lines
            .entry(span)
            .or_insert_with(|| SpanLines::new(line, span));
        let index = line.index.saturating_sub(lines.first);
        let before = lines.before.get(index).copied().unwrap_or(0.0);
        // Lines before this one are on its left, or on its right in text that
        // runs from right to left.
        let on_the_left = if line.line.rtl {
            lines.whole - before - width
        } else {
            before
        };
        (left - on_the_left, lines.whole)
    }

    /// Paints the backgrounds and boxes of the spans around `pieces`, a part
    /// of a line, that belong to opacity group `group`.
    pub(super) fn span_backgrounds(
        &mut self,
        line: &InlineLine<'_>,
        pieces: &[InlinePiece<'_>],
        group: usize,
    ) {
        if !line.edges.is_empty() {
            self.span_boxes(line, pieces, group);
            return;
        }
        let styles = &line.inline.styles;
        for piece in pieces.iter().filter(|piece| piece.fragment.width > 0.0) {
            // The outermost first.
            for background in styles[piece.part.style].backgrounds.iter() {
                let owner = &styles[background.owner];
                if owner.group == group && owner.visible {
                    self.span_background(line, piece, background);
                }
            }
        }
    }

    /// Paints the `background` of a span without a box behind `piece`.
    pub(super) fn span_background(
        &mut self,
        line: &InlineLine<'_>,
        piece: &InlinePiece<'_>,
        background: &InlineBackground,
    ) {
        let &InlinePiece {
            fragment,
            run,
            part,
            ..
        } = piece;
        // A span's own runs fill the band of their font; behind a nested
        // span, an enclosing span keeps its own band.
        let (height, ascent, descent) = if background.owner == part.style {
            (
                run.line_height().unwrap_or(line.line.height),
                run.ascent,
                run.descent,
            )
        } else {
            (
                background.line_height,
                background.ascent,
                background.descent,
            )
        };
        let leading = (height - ascent - descent) * 0.5;
        let (x, width) = line.extent(fragment, Some(background.owner));
        let bounds = Bounds {
            x,
            y: line.baseline - ascent - leading,
            width,
            height,
        };
        let gradient = background.gradient.as_deref();
        let is_covered = gradient.is_some_and(crate::style::Gradient::is_opaque);
        if let Some(fill) = background.fill.filter(|_| !is_covered) {
            self.rect(bounds.x, bounds.y, bounds.width, bounds.height, fill);
        }
        if let Some(gradient) = gradient {
            let (left, on_line) = line.extent_on_line(fragment, background.owner);
            let (x, width) = self.span_extent(line, background.owner, left, on_line);
            let area = Bounds { x, width, ..bounds };
            gradient::background(&mut self.items, bounds, &Radii::default(), gradient, area);
        }
    }

    /// Paints the glyphs of `pieces`, which are in source order, and their
    /// decoration lines over them. `pieces` all belong to opacity group
    /// `group`; those of a group inside of it are painted together.
    pub(super) fn inline_pieces(
        &mut self,
        line: &InlineLine<'_>,
        pieces: &[InlinePiece<'_>],
        group: usize,
        visible_end: usize,
    ) -> Result<(), Error> {
        let inner_group =
            |piece: &InlinePiece<'_>| line.inline.inner_group(piece.part.style, group);
        self.piece_lines(line, pieces, Layer::BelowGlyphs, |piece| {
            inner_group(piece).is_some()
        });
        let mark = self.content_mark(line.id);
        for pieces in pieces.chunk_by(|a, b| inner_group(a) == inner_group(b)) {
            if let Some(inner) = pieces.first().and_then(inner_group) {
                self.inline_group(line, pieces, inner, visible_end)?;
                continue;
            }
            for InlinePiece {
                fragment,
                run,
                part,
                ..
            } in pieces
            {
                let style = &line.inline.styles[part.style];
                if !style.visible {
                    continue;
                }
                self.mark(match mark {
                    Mark::Content(_) => Mark::Content(inline_key(line.id, part.tag)),
                    artifact => artifact,
                });
                let first = self.items.len();
                line.paragraph.emit_fragment_glyph_runs(
                    line.line,
                    fragment,
                    (line.x, line.baseline),
                    style.fill,
                    visible_end,
                    &mut self.glyphs,
                    &mut self.items,
                )?;
                if !line.edges.is_empty() {
                    self.trim_glyphs(first, line.outer_space(fragment), run.is_rtl());
                }
            }
        }
        self.mark(self.layout_mark());
        self.piece_lines(line, pieces, Layer::AboveGlyphs, |piece| {
            inner_group(piece).is_some()
        });
        Ok(())
    }

    /// Leaves the space of boxes at the ends out of the glyph runs from the
    /// item `first` on, which are those of a fragment: they are as wide as
    /// their text, for example to select it.
    fn trim_glyphs(&mut self, first: usize, (left, right): (f32, f32), is_rtl: bool) {
        let mut runs = self.items[first..]
            .iter_mut()
            .filter_map(|item| match item {
                DisplayItem::Glyphs(run) => Some(run),
                _ => None,
            });
        // A text from right to left has a run for each word, in reading order.
        let (at_start, at_end) = if is_rtl {
            ((0.0, right), (left, 0.0))
        } else {
            ((left, 0.0), (0.0, right))
        };
        let Some(run) = runs.next() else {
            return;
        };
        self.glyphs.trim(run, at_start.0, at_start.1);
        let run = runs.last().unwrap_or(run);
        self.glyphs.trim(run, at_end.0, at_end.1);
    }

    /// Paints the part of a span with an opacity that is on this line.
    fn inline_group(
        &mut self,
        line: &InlineLine<'_>,
        pieces: &[InlinePiece<'_>],
        group: usize,
        visible_end: usize,
    ) -> Result<(), Error> {
        let opacity = line.inline.styles[group].opacity;
        self.items.push(DisplayItem::PushOpacity(opacity));
        self.mark(self.layout_mark());
        self.span_backgrounds(line, pieces, group);
        self.inline_pieces(line, pieces, group, visible_end)?;
        self.end_group(DisplayItem::PopOpacity);
        Ok(())
    }
}
