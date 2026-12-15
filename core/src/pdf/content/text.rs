//! Showing glyph runs in a content stream.
//!
//! A run of glyphs is shown inside `BT`/`ET` with `Tj` (one string) or `TJ` (strings and
//! adjustments for the offsets and advances of the shaper). Runs of one font with solid RGB
//! fills take a persistent path that keeps `q`, the colour, `BT`, `Tr` and the font operator
//! open between runs (see `try_fast_pure_cid_run`).

use std::cell::RefCell;
use std::rc::Rc;

use super::{ContentBuilder, Target};
use crate::fonts::sfnt::GlyphId;
use crate::geometry::matrix::{Bounds, Matrix};
use crate::pdf::color::{Color, rgb};
use crate::pdf::configure::ValidationError;
use crate::pdf::num::NormalizedF32;
use crate::pdf::paint::{Fill, InnerPaint, Stroke};
use crate::pdf::resource::ResourceKind;
use crate::pdf::serialize::Serializer;
use crate::pdf::text::CidFont;
use crate::pdf::text::{
    ColoredGlyph, Font, FontContainer, FontIdentifier, Glyph, GlyphGrouper, GlyphSpan,
    GlyphSpanner, PDF_UNITS_PER_EM, PdfFont, use_text_spanner,
};
use crate::pdf::writer::types::TextRenderingMode;
use crate::pdf::writer::{Content, Name, Ref, TextStr};

/// An adjustment of the text position below this is not written.
fn is_negligible_text_offset(offset: f32) -> bool {
    offset.abs() <= 0.001
}

/// The font of the last fast run, with its resource name.
pub(super) struct CachedCidFont {
    font: Font,
    container: Rc<RefCell<FontContainer>>,
    res_ref: Ref,
    name_buf: [u8; 32],
    name_len: u8,
}

/// The `/fN size Tf` operator of the last font and size, formatted.
pub(super) struct CachedFontOp {
    key: Option<(Ref, u32)>,
    bytes: [u8; 48],
    len: u8,
}

impl Default for CachedFontOp {
    fn default() -> Self {
        Self {
            key: None,
            bytes: [0; 48],
            len: 0,
        }
    }
}

/// A glyph run and where it starts.
struct GlyphRun<'a, T> {
    glyphs: &'a [T],
    font: &'a Font,
    context_color: rgb::Color,
    text: &'a str,
    font_size: f32,
    x: f32,
    y: f32,
}

impl ContentBuilder {
    fn emit_font_op(&mut self, res_ref: Ref, name: Name<'_>, font_size: f32) {
        let key = (res_ref, font_size.to_bits());
        if self.cached_font_op.key == Some(key) && self.cached_font_op.len > 0 {
            let len = usize::from(self.cached_font_op.len);
            self.content
                .write_cached_font(&self.cached_font_op.bytes[..len]);
            return;
        }
        let len = self
            .content
            .set_font_cached(name, font_size, &mut self.cached_font_op.bytes);
        self.cached_font_op.key = (len > 0).then_some(key);
        self.cached_font_op.len = u8::try_from(len).unwrap_or(0);
    }

    /// Draws a run of glyphs with the fill and the stroke. `start` is the origin of the first
    /// glyph.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_glyphs<T: Glyph>(
        &mut self,
        start: (f32, f32),
        ser: &mut Serializer,
        fill: Option<&Fill>,
        stroke: Option<&Stroke>,
        context_color: rgb::Color,
        glyphs: &[T],
        font: &Font,
        text: &str,
        font_size: f32,
    ) {
        let fill = fill.filter(|fill| !fill.paint.is_empty_gradient());
        let stroke = stroke.filter(|stroke| !stroke.paint.is_empty_gradient());
        if fill.is_none() && stroke.is_none() {
            return;
        }

        if stroke.is_none()
            && !glyphs.is_empty()
            && let Some(fill) = fill
            && fill.opacity == NormalizedF32::ONE
            && self.can_use_fast_state()
            && let InnerPaint::Color(Color::Rgb(color)) = &fill.paint.0
            && !is_reversed(glyphs)
            && self.try_fast_pure_cid_run(start, ser, *color, glyphs, font, text, font_size)
        {
            return;
        }

        let run = GlyphRun {
            glyphs,
            font,
            context_color,
            text,
            font_size,
            x: start.0,
            y: start.1,
        };
        self.graphics_states.save_state();

        // PDF viewers show patterns inconsistently with fill and stroke opacities, so a
        // pattern carries its opacity itself.
        match (fill, stroke) {
            (Some(fill), Some(stroke)) => {
                self.set_glyph_fill_opacity(fill);
                self.set_glyph_stroke_opacity(stroke);
                self.fill_stroke_glyph_run(
                    ser,
                    TextRenderingMode::FillStroke,
                    Some(fill),
                    Some(stroke),
                    &run,
                );
            }
            (Some(fill), None) => {
                self.set_glyph_fill_opacity(fill);
                self.fill_stroke_glyph_run(ser, TextRenderingMode::Fill, Some(fill), None, &run);
            }
            (None, Some(stroke)) => {
                self.set_glyph_stroke_opacity(stroke);
                self.fill_stroke_glyph_run(
                    ser,
                    TextRenderingMode::Stroke,
                    None,
                    Some(stroke),
                    &run,
                );
            }
            (None, None) => {}
        }

        self.graphics_states.restore_state();
    }

    fn set_glyph_fill_opacity(&mut self, fill: &Fill) {
        if !matches!(fill.paint.0, InnerPaint::Pattern(_)) {
            self.set_fill_opacity(fill.opacity);
        }
    }

    fn set_glyph_stroke_opacity(&mut self, stroke: &Stroke) {
        if !matches!(stroke.paint.0, InnerPaint::Pattern(_)) {
            self.set_stroke_opacity(stroke.opacity);
            // Text drawn with `Tr 1` has the fill opacity as well in some viewers.
            self.set_fill_opacity(stroke.opacity);
        }
    }

    /// The bounding box of the glyphs is expensive, so it is only computed when it is used:
    /// for a stream that needs one (a form XObject), or for a paint that needs the box of
    /// what it paints (gradients).
    fn glyph_paint_bounds<T: Glyph>(&mut self, run: &GlyphRun<'_, T>, solid: bool) -> Bounds {
        if self.bbox_important || !solid {
            let bbox = glyphs_bbox(run.glyphs, run.x, run.y, run.font_size, run.font);
            self.expand_bbox(bbox);
            bbox
        } else {
            Bounds::UNIT
        }
    }

    fn glyph_fill_action<T: Glyph>(
        &mut self,
        ser: &mut Serializer,
        fill: &Fill,
        run: &GlyphRun<'_, T>,
    ) {
        let bounds = self.glyph_paint_bounds(run, matches!(fill.paint.0, InnerPaint::Color(_)));
        self.set_fill_properties(bounds, fill, ser);
    }

    fn glyph_stroke_action<T: Glyph>(
        &mut self,
        ser: &mut Serializer,
        stroke: &Stroke,
        run: &GlyphRun<'_, T>,
    ) {
        // The box does not account for the width of the stroke.
        let bounds = self.glyph_paint_bounds(run, matches!(stroke.paint.0, InnerPaint::Color(_)));
        self.set_stroke_properties(bounds, stroke, ser);
    }

    /// Shows the glyphs inside `BT`/`ET` with the paint set by the actions.
    fn fill_stroke_glyph_run<T: Glyph>(
        &mut self,
        ser: &mut Serializer,
        render_mode: TextRenderingMode,
        fill: Option<&Fill>,
        stroke: Option<&Stroke>,
        run: &GlyphRun<'_, T>,
    ) {
        if run.glyphs.is_empty() {
            return;
        }
        self.apply_isolated_op(
            ser,
            |_| {},
            |sb, ser| {
                // Glyph ranges that decrease are glyphs in reverse order: `/ReversedChars`.
                let reversed = is_reversed(run.glyphs);

                if let Some(fill) = fill {
                    sb.glyph_fill_action(ser, fill, run);
                }
                if let Some(stroke) = stroke {
                    sb.glyph_stroke_action(ser, stroke, run);
                }
                sb.content.begin_text();

                let font_container = ser.register_font_container(run.font);
                if !reversed
                    && sb.try_fill_stroke_pure_cid_run(ser, render_mode, &font_container, run)
                {
                    sb.content.end_text();
                    return;
                }

                let mut cur_x = run.x;
                let mut cur_y = run.y;
                let do_text_span = reversed
                    || use_text_spanner(
                        run.glyphs,
                        run.text,
                        run.context_color,
                        &mut font_container.borrow_mut(),
                    );

                if do_text_span {
                    // Separate the glyphs into runs that are encoded with actual text and
                    // runs that are not.
                    let spans = GlyphSpanner::new(
                        run.glyphs,
                        run.text,
                        reversed,
                        ser.settings.validators().requires_codepoint_mappings(),
                        run.context_color,
                        Rc::clone(&font_container),
                    );
                    for span in spans {
                        sb.fill_stroke_glyph_span(
                            &mut cur_x,
                            &mut cur_y,
                            span,
                            ser,
                            render_mode,
                            &font_container,
                            run,
                            reversed,
                        );
                    }
                } else {
                    sb.fill_stroke_glyph_span(
                        &mut cur_x,
                        &mut cur_y,
                        GlyphSpan::Unspanned(run.glyphs),
                        ser,
                        render_mode,
                        &font_container,
                        run,
                        reversed,
                    );
                }
                sb.content.end_text();
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_stroke_glyph_span<T: Glyph>(
        &mut self,
        cur_x: &mut f32,
        cur_y: &mut f32,
        span: GlyphSpan<'_, T>,
        ser: &mut Serializer,
        render_mode: TextRenderingMode,
        font_container: &Rc<RefCell<FontContainer>>,
        run: &GlyphRun<'_, T>,
        reversed: bool,
    ) {
        if let Some(text) = span.actual_text() {
            let mut marked = self
                .content
                .begin_marked_content_with_properties(Name(b"Span"));
            marked.properties().actual_text(TextStr(text));
        }
        if reversed {
            self.content.begin_marked_content(Name(b"ReversedChars"));
        }

        // Glyphs that one text operator can show: no y shift, one PDF font.
        let groups = GlyphGrouper::new(Rc::clone(font_container), run.context_color, span.glyphs());
        for group in groups {
            let borrowed = font_container.borrow();
            let Some(pdf_font) = borrowed.get_from_identifier(&group.font_identifier) else {
                continue;
            };

            let mode = if render_mode == TextRenderingMode::Fill || pdf_font.force_fill() {
                TextRenderingMode::Fill
            } else if render_mode == TextRenderingMode::FillStroke {
                TextRenderingMode::FillStroke
            } else {
                TextRenderingMode::Stroke
            };
            self.content.set_text_rendering_mode(mode);

            self.encode_consecutive_glyph_run(
                ser,
                cur_x,
                *cur_y - group.y_offset * run.font_size,
                &group.font_identifier,
                pdf_font,
                run.font_size,
                run.context_color,
                group.glyphs,
                run.text,
            );
            *cur_y -= group.y_advance * run.font_size;
        }

        if reversed {
            self.content.end_marked_content();
        }
        if span.actual_text().is_some() {
            self.content.end_marked_content();
        }
    }

    /// Encodes glyphs of one PDF font and one baseline with one text operator.
    #[allow(clippy::too_many_arguments)]
    fn encode_consecutive_glyph_run(
        &mut self,
        ser: &mut Serializer,
        cur_x: &mut f32,
        cur_y: f32,
        font_identifier: &FontIdentifier,
        pdf_font: PdfFont<'_>,
        size: f32,
        context_color: rgb::Color,
        glyphs: &[impl Glyph],
        text: &str,
    ) {
        let reference = ser.register_font_identifier(font_identifier.clone());
        let name = self.resources.register(ResourceKind::Font, reference);
        self.content.set_font(Name(name.as_bytes()), size);
        self.content
            .set_text_matrix(Matrix::from_row(1.0, 0.0, 0.0, -1.0, *cur_x, cur_y).pdf());

        let font = pdf_font.font();
        let is_last_resort = font.is_last_resort();
        for glyph in glyphs {
            if glyph.glyph_id() == GlyphId::new(0) || is_last_resort {
                register_notdef(ser, &font, glyph, text);
            }
        }

        // A single glyph without an x offset needs no individual positioning, so `Tj` is
        // used instead of `TJ`. Acrobat copies text wrongly if `/ActualText` is used at the
        // end of a line with `TJ`; with `Tj` it is fine.
        if let [glyph] = glyphs
            && is_negligible_text_offset(glyph.x_offset(1.0))
        {
            self.encode_single_glyph(cur_x, pdf_font, size, context_color, glyph);
            return;
        }
        self.encode_glyphs_with_individual_positioning(
            cur_x,
            pdf_font,
            size,
            context_color,
            glyphs,
        );
    }

    fn encode_single_glyph(
        &mut self,
        cur_x: &mut f32,
        pdf_font: PdfFont<'_>,
        size: f32,
        context_color: rgb::Color,
        glyph: &impl Glyph,
    ) {
        let Some(pdf_glyph) = pdf_font.get_gid(ColoredGlyph::new(glyph.glyph_id(), context_color))
        else {
            return;
        };
        self.scratch.clear();
        pdf_glyph.encode_into(&mut self.scratch);
        self.content
            .show_glyphs(&self.scratch, self.binary_glyph_strings);
        *cur_x += glyph.x_advance(size);
    }

    fn encode_glyphs_with_individual_positioning(
        &mut self,
        cur_x: &mut f32,
        pdf_font: PdfFont<'_>,
        size: f32,
        context_color: rgb::Color,
        glyphs: &[impl Glyph],
    ) {
        self.scratch.clear();
        let encoded = &mut self.scratch;
        let binary = self.binary_glyph_strings;
        let font = pdf_font.font();
        let font_upem = font.units_per_em();
        let pdf_upem = pdf_font.units_per_em();

        let mut adjustment = 0.0;
        let mut positioned = self.content.show_positioned();
        let mut items = positioned.items();

        for glyph in glyphs {
            let Some(pdf_glyph) =
                pdf_font.get_gid(ColoredGlyph::new(glyph.glyph_id(), context_color))
            else {
                continue;
            };

            let x_advance = glyph.x_advance(1.0) * pdf_upem;
            let font_advance = font
                .advance_width(glyph.glyph_id())
                .map(|n| (n / font_upem) * pdf_upem);
            let x_offset = glyph.x_offset(1.0) * pdf_upem;

            adjustment += x_offset;

            // Miniscule adjustments are not written.
            if !is_negligible_text_offset(adjustment) {
                if !encoded.is_empty() {
                    items.show_glyphs(encoded, binary);
                    encoded.clear();
                }
                // The adjustment is in thousandths of an em, even for Type 3 fonts.
                items.adjust(-(adjustment / pdf_upem * PDF_UNITS_PER_EM));
                adjustment = 0.0;
            }

            pdf_glyph.encode_into(encoded);

            if let Some(font_advance) = font_advance {
                adjustment += x_advance - font_advance;
            }
            adjustment -= x_offset;
            *cur_x += glyph.x_advance(size);
        }

        if !encoded.is_empty() {
            items.show_glyphs(encoded, binary);
        }
        drop(items);
        drop(positioned);
    }

    /// The path for a run of a CID font in which all glyphs share one baseline and none
    /// needs `/ActualText`: one pass maps the glyphs, nothing else is written first. `false`
    /// if the run does not qualify; the font has then not been changed beyond added glyphs.
    fn try_fill_stroke_pure_cid_run<T: Glyph>(
        &mut self,
        ser: &mut Serializer,
        render_mode: TextRenderingMode,
        font_container: &Rc<RefCell<FontContainer>>,
        run: &GlyphRun<'_, T>,
    ) -> bool {
        let mut container = font_container.borrow_mut();
        if !container.is_pure_cid() || run.glyphs.is_empty() {
            return false;
        }
        let glyphs = run.glyphs;
        let first_y_offset = glyphs[0].y_offset(1.0);
        if glyphs.len() > 1 && glyphs[0].y_advance(1.0) != 0.0 {
            return false;
        }

        let cid_font = container.cid_font_mut();
        let Some(has_notdef) = map_cid_run(
            cid_font,
            glyphs,
            run.text,
            first_y_offset,
            &mut self.cid_scratch,
        ) else {
            return false;
        };
        if has_notdef || cid_font.is_last_resort() {
            register_notdef_run(ser, cid_font, glyphs, run.text);
        }

        self.content.set_text_rendering_mode(render_mode);
        let reference = cid_font.font_object(ser);
        let name = self.resources.register(ResourceKind::Font, reference);
        self.content.set_font(Name(name.as_bytes()), run.font_size);
        let run_y = run.y - first_y_offset * run.font_size;
        self.content.set_flipped_text_matrix(run.x, run_y);

        encode_pure_cid_glyphs(
            &mut self.content,
            self.binary_glyph_strings,
            cid_font,
            glyphs,
            &self.cid_scratch,
        );
        true
    }

    /// The persistent-state path for opaque solid RGB runs at the root transform: the open
    /// `q`, the colour, `BT`, `Tr`, the resource name and the font operator are reused
    /// from run to run. `false` if the run does not qualify; nothing was written then.
    #[allow(clippy::too_many_arguments)]
    fn try_fast_pure_cid_run<T: Glyph>(
        &mut self,
        start: (f32, f32),
        ser: &mut Serializer,
        color: rgb::Color,
        glyphs: &[T],
        font: &Font,
        text: &str,
        font_size: f32,
    ) -> bool {
        let (x, ys) = start;
        let cache_hit = self
            .cached_cid_font
            .as_ref()
            .is_some_and(|cached| cached.font.ptr_eq(font));
        if !cache_hit {
            let container = ser.register_font_container(font);
            let reference = {
                let mut fc = container.borrow_mut();
                if !fc.is_pure_cid() {
                    return false;
                }
                fc.cid_font_mut().font_object(ser)
            };
            let name = self.resources.register(ResourceKind::Font, reference);
            let mut name_buf = [0u8; 32];
            let Some(target) = name_buf.get_mut(..name.len()) else {
                return false;
            };
            target.copy_from_slice(name.as_bytes());
            self.cached_cid_font = Some(CachedCidFont {
                font: font.clone(),
                container,
                res_ref: reference,
                name_buf,
                name_len: u8::try_from(name.len()).unwrap_or(0),
            });
        }

        let Some(first) = glyphs.first() else {
            return false;
        };
        let first_y_offset = first.y_offset(1.0);
        if glyphs.len() > 1 && first.y_advance(1.0) != 0.0 {
            return false;
        }

        // The glyphs are validated and mapped before any operator is written, so that a
        // bail-out leaves the content and the fast state untouched.
        let Some(cached) = &self.cached_cid_font else {
            return false;
        };
        let res_ref = cached.res_ref;
        let font_op_hit = self.cached_font_op.key == Some((res_ref, font_size.to_bits()))
            && self.cached_font_op.len > 0;
        let (name_buf, name_len) = if font_op_hit {
            ([0u8; 32], 0)
        } else {
            (cached.name_buf, usize::from(cached.name_len))
        };
        let container = Rc::clone(&cached.container);
        let mut fc = container.borrow_mut();
        let cid_font = fc.cid_font_mut();
        let Some(has_notdef) = map_cid_run(
            cid_font,
            glyphs,
            text,
            first_y_offset,
            &mut self.cid_scratch,
        ) else {
            return false;
        };
        if has_notdef || cid_font.is_last_resort() {
            register_notdef_run(ser, cid_font, glyphs, text);
        }

        if self.bbox_important {
            let bbox = glyphs_bbox(glyphs, x, ys, font_size, font);
            match &mut self.bbox {
                Some(existing) => existing.expand(&bbox),
                None => self.bbox = Some(bbox),
            }
        }

        self.ensure_root_scope();
        self.set_fast_rgb_fill(color, ser);
        if !self.fast.in_text {
            self.content.begin_text();
            self.fast.in_text = true;
        }
        if self.fast.text_mode != Some(TextRenderingMode::Fill) {
            self.content
                .set_text_rendering_mode(TextRenderingMode::Fill);
            self.fast.text_mode = Some(TextRenderingMode::Fill);
        }
        if font_op_hit {
            let len = usize::from(self.cached_font_op.len);
            self.content
                .write_cached_font(&self.cached_font_op.bytes[..len]);
        } else {
            self.emit_font_op(res_ref, Name(&name_buf[..name_len]), font_size);
        }
        let run_y = ys - first_y_offset * font_size;
        self.content.set_flipped_text_matrix(x, run_y);

        encode_pure_cid_glyphs(
            &mut self.content,
            self.binary_glyph_strings,
            cid_font,
            glyphs,
            &self.cid_scratch,
        );
        true
    }
}

/// Whether the text ranges of the glyphs decrease: the glyphs are in reverse order.
fn is_reversed<T: Glyph>(glyphs: &[T]) -> bool {
    glyphs.len() > 1
        && glyphs
            .windows(2)
            .all(|pair| pair[0].text_range().start >= pair[1].text_range().end)
}

/// Adds the glyphs to the CID font and sets their text. Returns `None` if the
/// run needs more than that (a glyph has other text already, two glyphs share
/// a cluster range, or the glyphs are not on one baseline), or `Some(has_notdef)`.
fn map_cid_run<T: Glyph>(
    cid_font: &mut CidFont,
    glyphs: &[T],
    text: &str,
    first_y_offset: f32,
    cids: &mut Vec<u16>,
) -> Option<bool> {
    let mut prev_start = usize::MAX;
    let mut prev_end = usize::MAX;
    let mut has_notdef = false;
    let text_bytes = text.as_bytes();
    cids.clear();
    cids.reserve(glyphs.len());

    for (index, glyph) in glyphs.iter().enumerate() {
        if index > 0 && (glyph.y_offset(1.0) != first_y_offset || glyph.y_advance(1.0) != 0.0) {
            return None;
        }
        let range = glyph.text_range();
        if range.start == prev_start && range.end == prev_end {
            return None;
        }
        let gid = glyph.glyph_id();
        if gid == GlyphId::new(0) {
            has_notdef = true;
        }
        let cid = cid_font.add_glyph(gid);
        if range.start + 1 == range.end && range.end <= text_bytes.len() {
            let byte = text_bytes[range.start];
            if byte != 0 && byte < 128 {
                let cached = cid_font.fast_ascii_byte(cid);
                if cached == byte {
                    cids.push(cid);
                    prev_start = range.start;
                    prev_end = range.end;
                    continue;
                }
                if cached != 0 {
                    return None;
                }
            }
        }
        let slice = text.get(range.clone()).unwrap_or("");
        match cid_font.get_codepoints(cid) {
            Some(existing) => {
                if existing != slice {
                    return None;
                }
            }
            None => cid_font.set_codepoints(cid, slice.to_string(), glyph.location()),
        }
        cids.push(cid);
        prev_start = range.start;
        prev_end = range.end;
    }
    Some(has_notdef)
}

fn register_notdef(ser: &mut Serializer, font: &Font, glyph: &impl Glyph, text: &str) {
    ser.register_validation_error(ValidationError::ContainsNotDefGlyph(
        font.clone(),
        glyph.location(),
        text.get(glyph.text_range()).unwrap_or("").to_string(),
    ));
}

/// Registers an error for each `.notdef` glyph, or for every glyph of the `LastResort` font.
fn register_notdef_run<T: Glyph>(
    ser: &mut Serializer,
    cid_font: &CidFont,
    glyphs: &[T],
    text: &str,
) {
    let is_last_resort = cid_font.is_last_resort();
    if !is_last_resort
        && glyphs
            .iter()
            .all(|glyph| glyph.glyph_id() != GlyphId::new(0))
    {
        return;
    }
    let font = cid_font.font();
    for glyph in glyphs {
        if glyph.glyph_id() == GlyphId::new(0) || is_last_resort {
            register_notdef(ser, &font, glyph, text);
        }
    }
}

/// The box around the glyphs. It is not exact: it can be too large, and in few cases too small.
fn glyphs_bbox<T: Glyph>(glyphs: &[T], x: f32, y: f32, size: f32, font: &Font) -> Bounds {
    let upem = font.units_per_em();
    let scaled = font
        .bbox()
        .transform(Matrix::from_scale(size / upem, -size / upem))
        .transform(Matrix::from_translate(x, y));
    let finite = [scaled.left, scaled.top, scaled.right, scaled.bottom]
        .iter()
        .all(|value| value.is_finite());
    let (mut left, mut top, mut right, mut bottom) = if finite {
        (scaled.left, scaled.top, scaled.right, scaled.bottom)
    } else {
        (x, y, x + 1.0, y + 1.0)
    };

    let (mut x, mut y) = (x, y);
    for glyph in glyphs {
        let x_offset = glyph.x_offset(size);
        let x_advance = glyph.x_advance(size);
        let y_offset = glyph.y_offset(size);
        let y_advance = glyph.y_advance(size);

        x += x_advance;
        y -= y_advance;

        left = left.min(x + x_offset);
        right = right.max(x + x_offset);
        top = top.min(y - y_offset);
        bottom = bottom.max(y - y_offset);
    }
    Bounds::from_ltrb(left, top, right, bottom)
}

/// Encodes mapped glyphs of a CID font. The glyphs up to the first adjustment are shown with
/// `Tj`; a run with adjustments uses `TJ`.
fn encode_pure_cid_glyphs<T: Glyph>(
    content: &mut Content,
    binary: bool,
    cid_font: &CidFont,
    glyphs: &[T],
    cids: &[u16],
) {
    if let ([glyph], [_]) = (glyphs, cids)
        && is_negligible_text_offset(glyph.x_offset(1.0))
    {
        content.show_cids(cids, binary);
        return;
    }

    let pdf_advances = cid_font.pdf_advances();
    let mut adjustment = 0.0_f32;
    let mut index = 0;

    // Accumulate glyphs until the first adjustment that is not negligible.
    while index < glyphs.len() {
        let glyph = &glyphs[index];
        let cid = cids[index];
        let x_offset = glyph.x_offset(PDF_UNITS_PER_EM);
        adjustment += x_offset;
        if !is_negligible_text_offset(adjustment) {
            break;
        }
        if let Some(&font_advance) = pdf_advances.get(usize::from(cid))
            && !font_advance.is_nan()
        {
            adjustment += glyph.x_advance(PDF_UNITS_PER_EM) - font_advance;
        }
        adjustment -= x_offset;
        index += 1;
    }

    if index == glyphs.len() {
        if !cids.is_empty() {
            content.show_cids(cids, binary);
        }
        return;
    }

    let mut positioned = content.show_positioned();
    let mut items = positioned.items();

    if index > 0 {
        items.show_cids(&cids[..index], binary);
    }
    items.adjust(-adjustment);
    adjustment = 0.0;

    let mut run_start = index;
    {
        let glyph = &glyphs[index];
        let cid = cids[index];
        let x_offset = glyph.x_offset(PDF_UNITS_PER_EM);
        if let Some(&font_advance) = pdf_advances.get(usize::from(cid))
            && !font_advance.is_nan()
        {
            adjustment += glyph.x_advance(PDF_UNITS_PER_EM) - font_advance;
        }
        adjustment -= x_offset;
        index += 1;
    }

    while index < glyphs.len() {
        let glyph = &glyphs[index];
        let cid = cids[index];
        let x_advance = glyph.x_advance(PDF_UNITS_PER_EM);
        let x_offset = glyph.x_offset(PDF_UNITS_PER_EM);

        adjustment += x_offset;
        if !is_negligible_text_offset(adjustment) {
            if run_start < index {
                items.show_cids(&cids[run_start..index], binary);
            }
            items.adjust(-adjustment);
            adjustment = 0.0;
            run_start = index;
        }

        if let Some(&font_advance) = pdf_advances.get(usize::from(cid))
            && !font_advance.is_nan()
        {
            adjustment += x_advance - font_advance;
        }
        adjustment -= x_offset;
        index += 1;
    }

    if run_start < glyphs.len() {
        items.show_cids(&cids[run_start..], binary);
    }
    drop(items);
    drop(positioned);
}

const _: Option<Target> = None;
