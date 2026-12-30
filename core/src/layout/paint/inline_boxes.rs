//! The boxes of spans on a line: padding, borders, rounded corners and
//! shadows. A span on several lines has one box that is cut where the lines
//! end, as in CSS: it is open there.

use std::ops::Range;

use super::inline::{InlineLine, InlinePiece};
use super::shapes::{Borders, Bounds, Radii};
use super::{Painter, gradient, shadow, shapes};
use crate::layout::inline::{InlineBackground, InlineBox};
use crate::text::LineFragment;

/// A span at pieces of a line that are next to each other.
struct SpanPart {
    /// The style of the span.
    span: usize,
    /// Its place among the backgrounds of its pieces.
    depth: usize,
    pieces: Range<usize>,
}

/// The spans with a background or a box around `pieces`, those around others
/// first.
fn span_parts(line: &InlineLine<'_>, pieces: &[InlinePiece<'_>]) -> Vec<SpanPart> {
    let mut parts: Vec<SpanPart> = Vec::new();
    // Those around the piece before, the outermost first.
    let mut open: Vec<usize> = Vec::new();
    for (index, piece) in pieces.iter().enumerate() {
        let around = &line.inline.styles[piece.part.style].backgrounds;
        let kept = open
            .iter()
            .zip(around.iter())
            .take_while(|(part, background)| parts[**part].span == background.owner)
            .count();
        open.truncate(kept);
        for &part in &open {
            parts[part].pieces.end = index + 1;
        }
        for (depth, background) in around.iter().enumerate().skip(kept) {
            open.push(parts.len());
            parts.push(SpanPart {
                span: background.owner,
                depth,
                pieces: index..index + 1,
            });
        }
    }
    parts.sort_by_key(|part| part.span);
    parts
}

impl InlineLine<'_> {
    /// The border box of the span with `background` and the box `frame`, from
    /// `left` on.
    pub(super) fn span_bounds(
        &self,
        background: &InlineBackground,
        frame: &InlineBox,
        left: f32,
        width: f32,
    ) -> Bounds {
        let InlineBox {
            border, padding, ..
        } = frame;
        let above = background.ascent + padding.top + border.top;
        Bounds {
            x: left,
            y: self.baseline - above,
            width,
            height: above + background.descent + padding.bottom + border.bottom,
        }
    }

    /// The area of the part of a link or an element with the style `span` in
    /// `fragment` on this line, whose top is at `top`: at least as high as the
    /// line, as its box and as those in it.
    pub(super) fn area(&self, fragment: &LineFragment, span: Option<usize>, top: f32) -> Bounds {
        let (x, width) = self.extent(fragment, span);
        let line = Bounds {
            x,
            y: top,
            width,
            height: self.line.height,
        };
        let (Some(span), Some(part)) = (span, self.part(fragment)) else {
            return line;
        };
        let styles = &self.inline.styles;
        // The styles of spans come after those of the spans around them.
        let around = styles[part.style].backgrounds.iter();
        around
            .filter(|background| background.owner >= span)
            .filter_map(|background| {
                let frame = styles[background.owner].frame.as_deref()?;
                Some(self.span_bounds(background, frame, x, width))
            })
            .fold(line, Bounds::union)
    }
}

impl Painter<'_, '_> {
    /// Paints the backgrounds and boxes of the spans around `pieces`, a part
    /// of a line, that belong to opacity group `group`.
    pub(super) fn span_boxes(
        &mut self,
        line: &InlineLine<'_>,
        pieces: &[InlinePiece<'_>],
        group: usize,
    ) {
        let styles = &line.inline.styles;
        let mut pieces = pieces.to_vec();
        pieces.sort_by_key(|piece| piece.index);
        for part in span_parts(line, &pieces) {
            let style = &styles[part.span];
            if style.group != group || !style.visible {
                continue;
            }
            let pieces = &pieces[part.pieces];
            let background = pieces
                .first()
                .and_then(|piece| styles[piece.part.style].backgrounds.get(part.depth));
            let Some(background) = background else {
                continue;
            };
            if let Some(frame) = style.frame.as_deref() {
                self.span_box(line, pieces, background, frame);
                continue;
            }
            for piece in pieces {
                if line.extent(piece.fragment, Some(part.span)).1 > 0.0 {
                    self.span_background(line, piece, background);
                }
            }
        }
    }

    /// Paints the box `frame` of a span around `pieces`.
    fn span_box(
        &mut self,
        line: &InlineLine<'_>,
        pieces: &[InlinePiece<'_>],
        background: &InlineBackground,
        frame: &InlineBox,
    ) {
        let span = background.owner;
        let fragments: Vec<_> = pieces.iter().map(|piece| piece.fragment).collect();
        let fragments = &fragments[line.in_box(&fragments, span)];
        let (Some(first), Some(last)) = (fragments.first(), fragments.last()) else {
            return;
        };
        let (left, _) = line.extent(first, Some(span));
        let (last_left, last_width) = line.extent(last, Some(span));
        let bounds = line.span_bounds(background, frame, left, last_left + last_width - left);
        if !(bounds.width > 0.0 && bounds.height > 0.0) {
            return;
        }
        let has_left = line.has_end(first, span, false);
        let has_right = line.has_end(last, span, true);
        // The whole box, as if all of its lines were next to each other.
        let whole = if has_left && has_right {
            bounds
        } else {
            let (x, width) = self.span_extent(line, span, bounds.x, bounds.width);
            Bounds { x, width, ..bounds }
        };
        let decoration = &frame.decoration;
        let font_size = line.inline.styles[span].paragraph.style.font_size;
        let radii = Radii::resolve(&decoration.radii, whole.width, whole.height, font_size)
            .slice_across(has_left, has_right)
            .fit(bounds.width, bounds.height);

        let gradient = decoration.gradient.as_deref();
        let is_covered = gradient.is_some_and(crate::style::Gradient::is_opaque);
        let fill = decoration.background.filter(|_| !is_covered);
        let is_opaque = is_covered || fill.is_some_and(|fill| fill.opacity >= 1.0);
        let shadows = &decoration.shadows;
        let ends = [true, has_right, true, has_left];
        let edge = shadow::Edge { bounds, radii };
        shadow::outer(&mut self.items, shadows, edge, ends, is_opaque);
        if let Some(fill) = fill {
            shapes::background(&mut self.items, bounds, &radii, fill);
        }
        let border = frame.border;
        if let Some(gradient) = gradient {
            let area = whole
                .inset([border.top, border.right, border.bottom, border.left])
                .unwrap_or(whole);
            gradient::background(&mut self.items, bounds, &radii, gradient, area);
        }
        let shown = |width: f32, is_end: bool| if is_end { width } else { 0.0 };
        let widths = [
            border.top,
            shown(border.right, has_right),
            border.bottom,
            shown(border.left, has_left),
        ];
        if !shadows.is_empty()
            && let Some(padding_box) = bounds.inset(widths)
        {
            let edge = shadow::Edge {
                bounds: padding_box,
                radii: radii.inset(widths),
            };
            shadow::inset(&mut self.items, shadows, edge, ends);
        }
        Borders {
            bounds,
            widths,
            colors: decoration.borders,
            line: decoration.line,
            radii,
        }
        .paint(&mut self.items);
    }
}
