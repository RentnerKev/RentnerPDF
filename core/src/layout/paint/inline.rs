//! The spans of a line of inline text: their backgrounds, glyphs and
//! decoration lines. A span with an opacity below 1 is painted as a group on
//! every line, at its place in the source order.

use super::Painter;
use crate::display::{ArtifactKind, DisplayItem, Mark};
use crate::error::Error;
use crate::layout::inline::{InlineContent, InlinePart};
use crate::layout::structure::inline_key;
use crate::layout::tree::BoxId;
use crate::text::{Line, LineFragment, Run, ShapedParagraph};

/// A line of a paragraph at its place on the page.
pub(super) struct InlineLine<'a> {
    pub(super) id: BoxId,
    pub(super) inline: &'a InlineContent,
    pub(super) paragraph: &'a ShapedParagraph,
    pub(super) line: &'a Line,
    /// The left edge of the paragraph's content.
    pub(super) x: f32,
    pub(super) baseline: f32,
}

/// A fragment of a line with its run and the inline part it belongs to.
#[derive(Clone, Copy)]
pub(super) struct InlinePiece<'a> {
    pub(super) fragment: &'a LineFragment,
    pub(super) run: &'a Run,
    pub(super) part: InlinePart,
}

impl InlineLine<'_> {
    /// The left edge of `fragment` on the page.
    pub(super) fn left(&self, fragment: &LineFragment) -> f32 {
        self.x + self.line.x + fragment.x
    }
}

impl Painter<'_, '_> {
    pub(super) fn layout_mark(&self) -> Mark {
        Mark::Artifact(self.artifact.unwrap_or(ArtifactKind::Layout))
    }

    /// Paints the backgrounds of the spans around `piece` that belong to
    /// opacity group `group`, outermost first.
    pub(super) fn span_backgrounds(
        &mut self,
        line: &InlineLine<'_>,
        piece: &InlinePiece<'_>,
        group: usize,
    ) {
        let &InlinePiece {
            fragment,
            run,
            part,
        } = piece;
        let styles = &line.inline.styles;
        for background in styles[part.style].backgrounds.iter() {
            if styles[background.owner].group != group {
                continue;
            }
            // A span's own runs fill the band of their font; behind a
            // nested span, an enclosing span keeps its own band.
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
            self.rect(
                line.left(fragment),
                line.baseline - ascent - leading,
                fragment.width,
                height,
                background.fill,
            );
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
        let mark = self.content_mark(line.id);
        for pieces in pieces.chunk_by(|a, b| inner_group(a) == inner_group(b)) {
            if let Some(inner) = pieces.first().and_then(inner_group) {
                self.inline_group(line, pieces, inner, visible_end)?;
                continue;
            }
            for InlinePiece { fragment, part, .. } in pieces {
                self.mark(match mark {
                    Mark::Content(_) => Mark::Content(inline_key(line.id, part.tag)),
                    artifact => artifact,
                });
                line.paragraph.emit_fragment_glyph_runs(
                    line.line,
                    fragment,
                    (line.x, line.baseline),
                    line.inline.styles[part.style].fill,
                    visible_end,
                    &mut self.glyphs,
                    &mut self.items,
                )?;
            }
        }
        self.mark(self.layout_mark());
        for piece in pieces.iter().filter(|piece| inner_group(piece).is_none()) {
            let style = &line.inline.styles[piece.part.style];
            for decoration in style.decorations.as_deref().unwrap_or(&[]) {
                self.rect(
                    line.left(piece.fragment),
                    line.baseline + decoration.offset,
                    piece.fragment.width,
                    decoration.thickness,
                    decoration.fill,
                );
            }
        }
        Ok(())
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
        for piece in pieces.iter().filter(|piece| piece.fragment.width > 0.0) {
            self.span_backgrounds(line, piece, group);
        }
        self.inline_pieces(line, pieces, group, visible_end)?;
        self.end_group();
        Ok(())
    }
}
