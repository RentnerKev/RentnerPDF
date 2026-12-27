//! `<text>` and `<tspan>`: the characters with their white space processed
//! by the SVG rules, split into chunks at absolute positions, shaped piece
//! by piece with the engine's text pipeline and registered fonts (font
//! fallback and bidi included) and anchored by `text-anchor`. The base
//! direction is the `<text>` element's `direction`, initially `ltr`.
//!
//! Only the first value of the `x`, `y`, `dx` and `dy` lists applies; text
//! on a path, `rotate` and baseline alignment are not supported.

use std::rc::Rc;

use super::convert::Converter;
use super::number::Scanner;
use super::style::{Style, TextAnchor};
use super::tree::is_svg;
use super::{Axis, Rect, Viewport};
use crate::display::{Fill, FillRule, Paint, TextItem, VectorFill, VectorOp};
use crate::error::{Error, ErrorCode};
use crate::text::unicode::is_upright_vertical;
use crate::text::{ParagraphStyle, TextDirection};
use crate::xml::Node;

/// Font sizes are shaped at most at this size and scaled beyond it (the
/// text pipeline's limit; SVG user units can be any size).
const MAX_SHAPING_SIZE: f64 = 14_400.0;

/// A run of characters with one style, starting at an optional position.
struct Piece {
    text: String,
    style: Rc<Style>,
    x: Option<f64>,
    y: Option<f64>,
    dx: f64,
    dy: f64,
    group: Option<usize>,
}

/// One opacity group in a text element. A span can remain in the same group
/// across several shaped runs and nested spans with their own styles.
struct Group {
    parent: Option<usize>,
    depth: usize,
    opacity: f32,
}

enum TextTask<'a, 'input> {
    Visit(Node<'a, 'input>, Rc<Style>, Option<usize>),
    Leave { pending: Pending, generation: usize },
}

/// A position that applies to the next character.
#[derive(Default, Clone, Copy)]
struct Pending {
    x: Option<f64>,
    y: Option<f64>,
    dx: f64,
    dy: f64,
}

impl Pending {
    fn is_set(&self) -> bool {
        self.x.is_some() || self.y.is_some() || self.dx != 0.0 || self.dy != 0.0
    }
}

/// A laid-out piece before its paint is resolved.
struct Placed {
    items: Vec<TextItem>,
    style: Rc<Style>,
    /// The piece's advance box.
    rect: Rect,
    group: Option<usize>,
}

impl Converter<'_, '_, '_> {
    /// The glyph runs of a `<text>` element and their bounding box; `None`
    /// when it draws nothing.
    pub(super) fn text(
        &mut self,
        node: Node<'_, '_>,
        style: &Style,
        viewport: Viewport,
    ) -> Result<Option<(Vec<VectorOp>, Rect)>, Error> {
        self.draw_text(node, style, viewport, false)
    }

    /// Text used as clip geometry. Fill, stroke and opacity do not affect
    /// the silhouettes of the glyphs.
    pub(super) fn text_clip(
        &mut self,
        node: Node<'_, '_>,
        style: &Style,
        viewport: Viewport,
    ) -> Result<Option<(Vec<VectorOp>, Rect)>, Error> {
        self.draw_text(node, style, viewport, true)
    }

    fn draw_text(
        &mut self,
        node: Node<'_, '_>,
        style: &Style,
        viewport: Viewport,
        clip: bool,
    ) -> Result<Option<(Vec<VectorOp>, Rect)>, Error> {
        let mut groups = Vec::new();
        let pieces = self.pieces(node, style, viewport, &mut groups)?;
        let vertical = style.vertical_text && pieces.iter().all(|piece| upright_text(&piece.text));
        if style.vertical_text && !vertical {
            self.warn(
                "vertical text with sideways glyphs is not supported; it is drawn horizontally",
            );
        }
        let inline = |point: (f64, f64)| if vertical { point.1 } else { point.0 };
        let mut pen = (0.0_f64, 0.0_f64);
        let mut placed: Vec<Placed> = Vec::new();
        // Pieces of the current chunk (indices into `placed`), its start
        // and its anchor.
        let mut chunk: Vec<usize> = Vec::new();
        let mut chunk_start = 0.0;
        let mut chunk_anchor = TextAnchor::Start;
        let mut first = true;
        for piece in pieces {
            let starts_chunk = piece.x.is_some() || piece.y.is_some() || first;
            if starts_chunk {
                anchor(
                    &mut placed,
                    &chunk,
                    chunk_anchor,
                    inline(pen) - chunk_start,
                    vertical,
                );
                chunk.clear();
                first = false;
                pen = (piece.x.unwrap_or(pen.0), piece.y.unwrap_or(pen.1));
                chunk_anchor = piece.style.text_anchor;
            }
            pen.0 += piece.dx;
            pen.1 += piece.dy;
            // SVG 2 shifts by `dx` and `dy` before anchoring: the first
            // character's shift moves the anchor point, later ones widen the
            // chunk.
            if starts_chunk {
                chunk_start = inline(pen);
            }
            let size = piece.style.font_size;
            if size <= 0.0 || !(size as f32).is_normal() || piece.text.is_empty() {
                continue;
            }
            let shaping_size = size.min(MAX_SHAPING_SIZE);
            let scale = size / shaping_size;
            let letter_spacing = (piece.style.letter_spacing / scale) as f32;
            if !letter_spacing.is_finite() {
                continue;
            }
            let paragraph = ParagraphStyle {
                font_family: piece.style.font_family.to_vec(),
                font_weight: piece.style.font_weight,
                font_style: piece.style.font_style,
                font_size: shaping_size as f32,
                letter_spacing,
                // The `<text>` element's `direction` (initially `ltr`) is
                // the base direction of every piece.
                direction: if vertical {
                    TextDirection::Ltr
                } else {
                    style.direction
                },
                ..ParagraphStyle::default()
            };
            let typesetter = self.typesetter().ok_or_else(|| {
                super::unsupported("text elements are not supported inside OpenType SVG glyphs")
            })?;
            let unregistered = typesetter
                .fonts()
                .unregistered_family(&paragraph.font_family);
            let (shaped, line) = if vertical {
                typesetter.shape_vertical_line(&piece.text, &paragraph)?
            } else {
                typesetter.shape_line(&piece.text, &paragraph)?
            };
            if let Some(family) = unregistered
                && !self.unregistered_families.contains(family)
            {
                self.unregistered_families.insert(family.to_owned());
            }
            let black = Fill {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                opacity: 1.0,
            };
            let items: Vec<TextItem> = shaped
                .paragraph
                .glyph_runs(&line, 0.0, 0.0, black)?
                .into_iter()
                .map(|mut run| {
                    let offset = f64::from(run.x) * scale;
                    let origin = if vertical {
                        // Glyph offsets in the PDF writer increase upwards.
                        // Accumulate vertical advances as downward offsets.
                        let mut advance = 0.0;
                        for glyph in &mut run.glyphs {
                            glyph.y_offset -= advance;
                            advance += glyph.advance;
                            glyph.advance = 0.0;
                        }
                        (pen.0, pen.1 + offset)
                    } else {
                        (pen.0 + offset, pen.1)
                    };
                    TextItem {
                        font: run.font,
                        size: (f64::from(run.size) * scale) as f32,
                        x: origin.0 as f32,
                        baseline: origin.1 as f32,
                        text: run.text,
                        glyphs: run.glyphs,
                        fill: None,
                        stroke: None,
                    }
                })
                .collect();
            let advance = f64::from(line.width) * scale;
            if !advance.is_finite() {
                continue;
            }
            let rect = if vertical {
                let rect = Rect {
                    x: pen.0 - size / 2.0,
                    y: pen.1,
                    width: size,
                    height: advance,
                };
                pen.1 += advance;
                rect
            } else {
                let ascent = f64::from(shaped.strut_ascent) * size;
                let descent = f64::from(shaped.strut_descent) * size;
                let rect = Rect {
                    x: pen.0,
                    y: pen.1 - ascent,
                    width: advance,
                    height: ascent + descent,
                };
                pen.0 += advance;
                rect
            };
            chunk.push(placed.len());
            placed.push(Placed {
                items,
                style: Rc::clone(&piece.style),
                rect,
                group: piece.group,
            });
        }
        anchor(
            &mut placed,
            &chunk,
            chunk_anchor,
            inline(pen) - chunk_start,
            vertical,
        );
        let Some(bounds) = placed.iter().map(|piece| piece.rect).reduce(Rect::union) else {
            return Ok(None);
        };
        let mut ops = Vec::new();
        let mut active = Vec::new();
        for Placed {
            items,
            style,
            group,
            ..
        } in placed
        {
            if !style.visible || items.is_empty() {
                continue;
            }
            let (fill, stroke) = if clip {
                (
                    Some(VectorFill {
                        paint: Paint::Color([0.0; 3]),
                        opacity: 1.0,
                        rule: FillRule::NonZero,
                    }),
                    None,
                )
            } else {
                (
                    self.fill(&style, &|| Some(bounds), viewport)?,
                    self.stroke(&style, &|| Some(bounds), viewport)?,
                )
            };
            if fill.is_none() && stroke.is_none() {
                continue;
            }
            for mut item in items
                .into_iter()
                .filter(|item| item.x.is_finite() && item.baseline.is_finite())
            {
                if !clip {
                    switch_groups(&mut ops, &groups, &mut active, group);
                }
                item.fill.clone_from(&fill);
                item.stroke.clone_from(&stroke);
                ops.push(VectorOp::Text(Box::new(item)));
            }
        }
        switch_groups(&mut ops, &groups, &mut active, None);
        Ok(Some((ops, bounds)))
    }

    /// The characters of `<text>` as styled pieces, with SVG white space
    /// processing: without `xml:space="preserve"`, line breaks are removed,
    /// tabs become spaces, spaces collapse and leading and trailing spaces
    /// are removed.
    fn pieces(
        &mut self,
        node: Node<'_, '_>,
        style: &Style,
        viewport: Viewport,
        groups: &mut Vec<Group>,
    ) -> Result<Vec<Piece>, Error> {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut pending = self.position(node, style, viewport, Pending::default());
        let mut last_space = true;
        // Nodes to visit in document order, with their parent's style.
        let root = Rc::new(style.clone());
        let mut generation = 0;
        let mut stack: Vec<_> = node
            .children()
            .rev()
            .map(|child| TextTask::Visit(child, Rc::clone(&root), None))
            .collect();
        while let Some(task) = stack.pop() {
            self.cancel.check()?;
            let (child, parent, group) = match task {
                TextTask::Visit(child, parent, group) => (child, parent, group),
                TextTask::Leave {
                    pending: outer,
                    generation: start,
                } => {
                    if generation == start {
                        pending = outer;
                    }
                    continue;
                }
            };
            if child.is_text() {
                let text = child.text().unwrap_or_default();
                if self.characters(
                    text,
                    &parent,
                    group,
                    &mut pending,
                    &mut last_space,
                    &mut pieces,
                )? {
                    generation += 1;
                }
                continue;
            }
            if !is_svg(child) {
                continue;
            }
            match child.tag_name().name() {
                "tspan" | "a" => {}
                "textPath" => {
                    self.warn(
                        "text on a path (<textPath>) is not supported; its text is not drawn",
                    );
                    continue;
                }
                _ => continue,
            }
            self.charge(1)?;
            let child_style = Rc::new(self.tree.style(child, &parent)?);
            if !child_style.displayed {
                continue;
            }
            self.warn_text_span(&child_style);
            let group = if child_style.opacity < 1.0 {
                let id = groups.len();
                groups.push(Group {
                    parent: group,
                    depth: group.map_or(0, |id| groups[id].depth + 1),
                    opacity: child_style.opacity as f32,
                });
                Some(id)
            } else {
                group
            };
            stack.push(TextTask::Leave {
                pending,
                generation,
            });
            pending = self.position(child, &child_style, viewport, pending);
            stack.extend(
                child
                    .children()
                    .rev()
                    .map(|grandchild| TextTask::Visit(grandchild, Rc::clone(&child_style), group)),
            );
        }
        // Trailing spaces go (white space collapses per text element).
        for piece in pieces.iter_mut().rev() {
            if piece.style.preserve_space {
                break;
            }
            let trimmed = piece.text.trim_end_matches(' ').len();
            piece.text.truncate(trimmed);
            if !piece.text.is_empty() {
                break;
            }
        }
        Ok(pieces)
    }

    /// Appends the characters of a text node.
    fn characters(
        &mut self,
        text: &str,
        style: &Rc<Style>,
        group: Option<usize>,
        pending: &mut Pending,
        last_space: &mut bool,
        pieces: &mut Vec<Piece>,
    ) -> Result<bool, Error> {
        if text.len() > self.text_bytes {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                format!(
                    "the SVG has more than {} bytes of text",
                    self.limits.max_text_bytes
                ),
            ));
        }
        self.text_bytes -= text.len();
        let mut appended = false;
        for c in text.chars() {
            let c = if style.preserve_space {
                match c {
                    '\n' | '\r' | '\t' => ' ',
                    c => c,
                }
            } else {
                match c {
                    '\n' | '\r' => continue,
                    '\t' | ' ' => {
                        if *last_space {
                            continue;
                        }
                        ' '
                    }
                    c => c,
                }
            };
            *last_space = c == ' ';
            let same_style = pieces
                .last()
                .is_some_and(|piece| Rc::ptr_eq(&piece.style, style));
            if pending.is_set() || !same_style {
                pieces.push(Piece {
                    text: String::new(),
                    style: Rc::clone(style),
                    x: pending.x,
                    y: pending.y,
                    dx: pending.dx,
                    dy: pending.dy,
                    group,
                });
                *pending = Pending::default();
            }
            if let Some(piece) = pieces.last_mut() {
                piece.text.push(c);
                appended = true;
            }
        }
        Ok(appended)
    }

    /// `pending` with the position attributes of `node` applied.
    fn position(
        &mut self,
        node: Node<'_, '_>,
        style: &Style,
        viewport: Viewport,
        mut pending: Pending,
    ) -> Pending {
        let first = |name: &str, axis: Axis, this: &mut Self| {
            let value = node.attribute(name)?;
            let mut scanner = Scanner::new(value);
            scanner.skip_spaces();
            let length = scanner.length()?;
            scanner.skip_separator();
            if !scanner.is_end() {
                this.warn(
                    "per-character positions (lists in x, y, dx and dy) are not supported; the first value applies",
                );
            }
            Some(this.resolve(length, axis, style, viewport))
        };
        // SVG 2 resolves each attribute on its own: the innermost element
        // that sets it for the next character wins, and an absolute
        // position keeps the shift an outer element set.
        if let Some(x) = first("x", Axis::X, self) {
            pending.x = Some(x);
        }
        if let Some(y) = first("y", Axis::Y, self) {
            pending.y = Some(y);
        }
        if let Some(dx) = first("dx", Axis::X, self) {
            pending.dx = dx;
        }
        if let Some(dy) = first("dy", Axis::Y, self) {
            pending.dy = dy;
        }
        if node.attribute("rotate").is_some() {
            self.warn("rotated characters (rotate) are not supported; they are drawn upright");
        }
        if node.attribute("textLength").is_some() {
            self.warn("textLength is not supported; the text keeps its natural width");
        }
        pending
    }
}

fn switch_groups(
    ops: &mut Vec<VectorOp>,
    groups: &[Group],
    active: &mut Vec<usize>,
    mut target: Option<usize>,
) {
    if active.last().copied() == target {
        return;
    }
    let mut opens = Vec::new();
    while let Some(id) = target {
        let group = &groups[id];
        if active.get(group.depth) == Some(&id) {
            break;
        }
        opens.push(id);
        target = group.parent;
    }
    let keep = target.map_or(0, |id| groups[id].depth + 1);
    ops.extend((keep..active.len()).map(|_| VectorOp::Pop));
    active.truncate(keep);
    for id in opens.into_iter().rev() {
        ops.push(VectorOp::PushOpacity(groups[id].opacity));
        active.push(id);
    }
}

/// Upright glyphs and glyphs with upright vertical forms (UAX #50).
fn upright_text(text: &str) -> bool {
    text.chars().all(|ch| {
        ch == ' '
            || is_upright_vertical(ch)
            || matches!(ch, '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
    })
}

/// Moves a finished chunk along its inline axis by its text anchor.
fn anchor(
    placed: &mut [Placed],
    chunk: &[usize],
    anchor: TextAnchor,
    advance: f64,
    vertical: bool,
) {
    let shift = match anchor {
        TextAnchor::Start => return,
        TextAnchor::Middle => -advance / 2.0,
        TextAnchor::End => -advance,
    };
    for index in chunk {
        if let Some(piece) = placed.get_mut(*index) {
            if vertical {
                piece.rect.y += shift;
            } else {
                piece.rect.x += shift;
            }
            for item in &mut piece.items {
                let inline = if vertical {
                    &mut item.baseline
                } else {
                    &mut item.x
                };
                *inline = (f64::from(*inline) + shift) as f32;
            }
        }
    }
}
