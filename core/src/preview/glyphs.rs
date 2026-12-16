//! The fonts of a list: the glyph outlines a client does not hold yet.

use std::hash::Hash;

use crate::error::{Error, ErrorCode};
use crate::fonts::sfnt::GlyphId;
use crate::geometry::BezPath;
use crate::hash::{FxHashMap, FxHashSet, SipHasher13};
use crate::pdf::text::{Font, GlyphOutlines, OutlineBuilder, has_color_glyph};
use crate::text::{FontInstance, FontRegistry};

use super::request::PreviewRequest;
use super::sink::Sink;

struct Slot {
    font: Font,
    key: u64,
    /// The text box around the baseline, in ems.
    ascent: f32,
    descent: f32,
    /// Glyphs the list has to carry, in the order of their first use.
    glyphs: Vec<u16>,
    added: FxHashSet<u16>,
}

pub(super) struct Fonts<'a> {
    pub(super) registry: &'a FontRegistry,
    slots: Vec<Slot>,
    ids: FxHashMap<FontInstance, usize>,
}

impl<'a> Fonts<'a> {
    pub(super) fn new(registry: &'a FontRegistry) -> Self {
        Self {
            registry,
            slots: Vec::new(),
            ids: FxHashMap::default(),
        }
    }

    /// The slot of a font instance.
    pub(super) fn slot(&mut self, instance: &FontInstance) -> Result<usize, Error> {
        if let Some(&slot) = self.ids.get(instance) {
            return Ok(slot);
        }
        let font = self
            .registry
            .pdf_font(instance)
            .ok_or_else(|| Error::new(ErrorCode::UnsupportedFont, "font missing in a preview"))?;
        let slot = self.slots.len();
        let (ascent, descent) = text_box(self.registry, instance);
        self.slots.push(Slot {
            key: font_key(&font, instance),
            font,
            ascent,
            descent,
            glyphs: Vec::new(),
            added: FxHashSet::default(),
        });
        self.ids.insert(instance.clone(), slot);
        Ok(slot)
    }

    pub(super) fn key(&self, slot: usize) -> u64 {
        self.slots.get(slot).map_or(0, |slot| slot.key)
    }

    /// Adds a glyph of an encoded page to the list.
    pub(super) fn add(&mut self, slot: usize, glyph: u16) {
        if let Some(slot) = self.slots.get_mut(slot)
            && slot.added.insert(glyph)
        {
            slot.glyphs.push(glyph);
        }
    }

    /// The font of a slot when it has a color glyph for `glyph`.
    pub(super) fn color_font(&self, slot: usize, glyph: u16) -> Option<Font> {
        let font = &self.slots.get(slot)?.font;
        has_color_glyph(font, GlyphId::new(u32::from(glyph))).then(|| font.clone())
    }

    pub(super) fn write(&self, out: &mut Sink, request: &PreviewRequest) {
        let missing: Vec<(&Slot, Vec<u16>)> = self
            .slots
            .iter()
            .filter_map(|slot| {
                let known = request.known_glyphs.get(&slot.key);
                let glyphs: Vec<u16> = slot
                    .glyphs
                    .iter()
                    .copied()
                    .filter(|glyph| known.is_none_or(|known| !known.contains(glyph)))
                    .collect();
                (known.is_none() || !glyphs.is_empty()).then_some((slot, glyphs))
            })
            .collect();
        out.count(missing.len());
        for (slot, glyphs) in missing {
            out.raw(&slot.key.to_le_bytes());
            out.f32(slot.font.units_per_em());
            out.f32s(&[slot.ascent, slot.descent]);
            out.count(glyphs.len());
            for glyph in glyphs {
                out.varint(u32::from(glyph));
                out.outline(&outline(&slot.font, glyph));
            }
        }
    }
}

/// The extent of selectable text above and below its baseline, in ems.
pub(super) fn text_box(registry: &FontRegistry, instance: &FontInstance) -> (f32, f32) {
    registry
        .face(instance.id)
        .map_or((0.8, 0.2), |face| (face.ascent, face.descent))
}

/// The outline of a glyph in font units, y up; empty for blank glyphs.
pub(super) fn outline(font: &Font, glyph: u16) -> BezPath {
    let path = || {
        let outlines = GlyphOutlines::new(font)?;
        let mut pen = OutlineBuilder::new();
        outlines
            .get(GlyphId::new(u32::from(glyph)))?
            .draw(&mut pen)
            .ok()?;
        Some(pen.finish()?.to_bez_path())
    };
    path().unwrap_or_default()
}

/// Identifies the glyph IDs of a face across renders. The start of a font
/// file holds its table checksums.
fn font_key(font: &Font, instance: &FontInstance) -> u64 {
    let data: &[u8] = font.font_data().as_ref();
    let mut state = SipHasher13::new();
    data.len().hash(&mut state);
    data.get(..1024).unwrap_or(data).hash(&mut state);
    instance.variation.hash(&mut state);
    font.index().hash(&mut state);
    state.finish128() as u64
}
