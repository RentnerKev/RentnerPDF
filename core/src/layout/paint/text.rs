//! Paragraphs, texts with placeholders and running totals.

use std::ops::Range;

use super::Painter;
use super::inline::{InlineLine, InlinePiece};
use super::shapes::Bounds;
use super::text_lines::{Layer, Stretch};
use crate::display::LinkArea;
use crate::error::{Error, ErrorCode};
use crate::layout::fields::Facts;
use crate::layout::inline::InlineContent;
use crate::layout::structure::inline_key;
use crate::layout::text::TextLeaf;
use crate::layout::tree::{BoxId, BoxTree};
use crate::table::TotalsContent;
use crate::text::{Line, ShapedParagraph, Typesetter};

/// Reshapes texts with placeholders for the page they are painted on.
pub(super) struct FieldPaint<'f> {
    pub(super) typesetter: Typesetter<'f>,
    pub(super) facts: &'f Facts,
}

impl FieldPaint<'_> {
    /// `leaf` with the values of page `page`, when they differ from the
    /// text it was laid out with.
    pub(super) fn text(
        &mut self,
        tree: &BoxTree,
        id: BoxId,
        leaf: &TextLeaf,
        page: usize,
    ) -> Result<Option<TextLeaf>, Error> {
        let Some(fields) = leaf.fields.as_ref() else {
            return Ok(None);
        };
        let Some(text) = self.facts.changed_text(fields, page, tree.max_text_bytes)? else {
            return Ok(None);
        };
        let width = tree.node(id).layout.content_box_width();
        leaf.with_resolved_text(&mut self.typesetter, &text, width)
            .map(Some)
    }
}

impl Painter<'_, '_> {
    /// A running-total row: its label and empty cells as built, its sum
    /// cells with the texts shaped for this page.
    pub(super) fn totals(&mut self, row: BoxId, x: f32, y: f32, texts: Range<usize>) {
        let tree = self.tree;
        let Some((_, generated)) = tree.generated_row(row) else {
            return;
        };
        self.overrides = generated
            .cells
            .iter()
            .filter(|cell| cell.content == TotalsContent::Sum)
            .map(|cell| cell.text)
            .zip(texts)
            .collect();
        self.subtree(row, x, y);
        self.overrides.clear();
    }

    /// The text of `leaf` with page `page`'s values, if it has placeholders
    /// whose values differ from those it was laid out with.
    pub(super) fn field_text(
        &mut self,
        id: BoxId,
        leaf: &TextLeaf,
        page: usize,
    ) -> Option<TextLeaf> {
        let tree = self.tree;
        match self.fields.as_mut()?.text(tree, id, leaf, page) {
            Ok(leaf) => leaf,
            Err(error) => {
                self.error.get_or_insert_with(|| error.at(tree.path(id)));
                None
            }
        }
    }

    /// Lines `range` of `leaf`, the text of box `id`, at `x`; `top` is the
    /// top of the first line.
    pub(super) fn lines(
        &mut self,
        id: BoxId,
        leaf: &TextLeaf,
        x: f32,
        top: f32,
        range: Range<usize>,
    ) {
        let node = self.tree.node(id);
        let layout = &node.layout;
        let content_x = x + layout.border.left + layout.padding.left;
        let lines = &leaf.lines.lines;
        if range.start == 0 && !self.tree.list_marks.is_empty() {
            self.text_marks(id, x, lines.first(), (content_x, top));
        }
        if !(node.visible || leaf.inline.as_ref().is_some_and(|inline| inline.is_shown())) {
            return;
        }
        let paragraph = leaf
            .lines
            .paragraph
            .as_deref()
            .unwrap_or(&leaf.shaped().paragraph);
        if !self.tree.notes.is_empty()
            && let Some(inline) = leaf.inline.as_deref()
        {
            self.text_notes(inline, leaf, paragraph, range.clone(), (content_x, top));
        }
        let Some(first_top) = lines.get(range.start).map(|line| line.top) else {
            return;
        };
        let content = self.tagged.then(|| self.content_mark(id));
        let figure = if self.tagged { self.figure(id) } else { None };
        for line in lines.get(range).unwrap_or(&[]) {
            let line_top = top + (line.top - first_top);
            let baseline = line_top + line.baseline;
            if let Some(figure) = figure {
                let left = content_x + line.x;
                self.figure_rect(
                    figure,
                    [left, line_top, left + line.width, line_top + line.height],
                );
            }
            let runs = match leaf.inline.as_deref() {
                Some(inline) => {
                    self.inline_line(id, inline, paragraph, (lines, line), (content_x, line_top))
                }
                None => {
                    if leaf.decorations.is_some() {
                        self.leaf_lines(leaf, line, content_x, baseline, Layer::BelowGlyphs);
                    }
                    if let Some(content) = content {
                        self.push_span(self.items.len(), content);
                    }
                    paragraph.emit_glyph_runs(
                        line,
                        content_x,
                        baseline,
                        leaf.fill,
                        &mut self.glyphs,
                        &mut self.items,
                    )
                }
            };
            if let Err(error) = runs {
                self.error
                    .get_or_insert_with(|| error.at(self.tree.path(id)));
                return;
            }
            if leaf.inline.is_none() && leaf.decorations.is_some() {
                self.leaf_lines(leaf, line, content_x, baseline, Layer::AboveGlyphs);
            }
        }
    }

    /// Paints the decoration lines in `layer` of a line of plain text. They
    /// span its content without hanging spaces. Like those of inline text,
    /// they are layout artifacts.
    fn leaf_lines(&mut self, leaf: &TextLeaf, line: &Line, x: f32, baseline: f32, layer: Layer) {
        let decorations = leaf.decorations.as_deref().unwrap_or(&[]);
        let stretch = Stretch {
            x: x + line.x,
            width: line.width,
            clusters: line.clusters.len(),
        };
        for decoration in decorations.iter().filter(|line| line.is_in(layer)) {
            self.mark(self.layout_mark());
            self.text_line(decoration, stretch, baseline);
        }
    }

    /// A line of inline text, one of `lines`, whose content starts at
    /// `content_x` and whose top is at `top`.
    fn inline_line(
        &mut self,
        id: BoxId,
        inline: &InlineContent,
        paragraph: &ShapedParagraph,
        (lines, line): (&[Line], &Line),
        (content_x, top): (f32, f32),
    ) -> Result<(), Error> {
        let at = InlineLine {
            id,
            inline,
            paragraph,
            lines,
            line,
            x: content_x,
            baseline: top + line.baseline,
        };
        // In visual order.
        let mut pieces = Vec::with_capacity(line.fragments.len());
        for fragment in &line.fragments {
            let run = paragraph.runs.get(fragment.run);
            let (Some(run), Some(part)) = (run, at.part(fragment)) else {
                return Err(Error::new(
                    ErrorCode::Internal,
                    "missing inline paint style",
                ));
            };
            pieces.push(InlinePiece {
                fragment,
                run,
                part,
            });
        }
        self.mark(self.layout_mark());
        let mut link_fragment: Option<(u32, Bounds)> = None;
        // Merge only adjacent areas belonging to the same link on this line.
        for piece in &pieces {
            let InlinePiece { fragment, part, .. } = piece;
            if fragment.width <= 0.0 {
                continue;
            }
            self.span_backgrounds(&at, piece, 0);
            if !inline.styles[part.style].visible {
                continue;
            }
            let x = at.left(fragment);
            match (link_fragment.take(), part.link) {
                (Some((owner, mut bounds)), Some(next))
                    if owner == next && x <= bounds.x + bounds.width + 1e-3 =>
                {
                    bounds.width = bounds.width.max(x + fragment.width - bounds.x);
                    link_fragment = Some((owner, bounds));
                }
                (previous, next) => {
                    if let Some((owner, bounds)) = previous {
                        self.inline_link(id, inline, owner, bounds);
                    }
                    link_fragment = next.map(|owner| {
                        (
                            owner,
                            Bounds {
                                x,
                                y: top,
                                width: fragment.width,
                                height: line.height,
                            },
                        )
                    });
                }
            }
        }
        if let Some((owner, bounds)) = link_fragment {
            self.inline_link(id, inline, owner, bounds);
        }
        if self.tree.records_elements {
            self.inline_elements(
                inline,
                pieces
                    .iter()
                    .filter(|piece| {
                        piece.fragment.width > 0.0 && inline.styles[piece.part.style].visible
                    })
                    .map(|piece| {
                        let fragment = piece.fragment;
                        (piece.part.element, at.left(fragment), fragment.width)
                    }),
                (top, line.height),
            );
        }

        // Emit glyphs in source order while keeping their visual positions.
        pieces.sort_by_key(|piece| piece.fragment.clusters.start);
        let visible_end = pieces.last().map_or(0, |piece| piece.fragment.clusters.end);
        self.inline_pieces(&at, &pieces, 0, visible_end)
    }

    /// Records the elements of a line; `parts` are its fragments in visual
    /// order with their element, left edge and width.
    fn inline_elements(
        &mut self,
        inline: &InlineContent,
        parts: impl Iterator<Item = (Option<u32>, f32, f32)>,
        (y, height): (f32, f32),
    ) {
        let mut areas: Vec<(u32, Bounds)> = Vec::new();
        let mut last = None;
        for (element, x, width) in parts {
            if let Some(element) = element {
                match areas.last_mut() {
                    Some((owner, area)) if *owner == element && last == Some(element) => {
                        area.width = area.width.max(x + width - area.x);
                    }
                    _ => areas.push((
                        element,
                        Bounds {
                            x,
                            y,
                            width,
                            height,
                        },
                    )),
                }
            }
            last = element;
        }
        for (owner, area) in areas {
            let element = inline
                .tags
                .get(owner as usize)
                .and_then(|node| node.element.as_ref());
            self.element(element, area);
        }
    }

    fn inline_link(
        &mut self,
        paragraph: BoxId,
        inline: &InlineContent,
        owner: u32,
        bounds: Bounds,
    ) {
        let Some(link) = inline
            .tags
            .get(owner as usize)
            .and_then(|node| node.link.as_ref())
        else {
            return;
        };
        if let Some(bounds) = self.visible_link_area(bounds) {
            self.links.push(LinkArea {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
                target: link.target.clone(),
                key: inline_key(paragraph, owner),
                alt: self.tagged.then(|| link.label.clone()),
            });
        }
    }
}
