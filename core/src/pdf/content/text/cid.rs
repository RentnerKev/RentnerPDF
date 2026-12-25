//! The fast path for runs of one CID font.

use std::cell::RefCell;
use std::rc::Rc;

use super::{GlyphRun, glyphs_bbox, is_negligible_text_offset};
use crate::fonts::sfnt::GlyphId;
use crate::pdf::color::rgb;
use crate::pdf::configure::ValidationError;
use crate::pdf::content::ContentBuilder;
use crate::pdf::resource::ResourceKind;
use crate::pdf::serialize::Serializer;
use crate::pdf::text::{CidFont, Font, FontContainer, Glyph, PDF_UNITS_PER_EM};
use crate::pdf::writer::types::TextRenderingMode;
use crate::pdf::writer::{Content, Name, Ref};

/// The font of the last fast run, with its resource name.
pub(in crate::pdf::content) struct CachedCidFont {
    pub(super) font: Font,
    container: Rc<RefCell<FontContainer>>,
    res_ref: Ref,
    name_buf: [u8; 32],
    name_len: u8,
}

impl ContentBuilder {
    /// The path for a run of a CID font in which all glyphs share one baseline and none
    /// needs `/ActualText`: one pass maps the glyphs, nothing else is written first. `false`
    /// if the run does not qualify; the font has then not been changed beyond added glyphs.
    pub(super) fn try_fill_stroke_pure_cid_run<T: Glyph>(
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
    pub(super) fn try_fast_pure_cid_run<T: Glyph>(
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

pub(super) fn register_notdef(ser: &mut Serializer, font: &Font, glyph: &impl Glyph, text: &str) {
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
