//! Glyph data shared by the display items of one physical page.

use std::collections::HashMap;
use std::ops::Range;

use super::{DisplayItem, Fill, GlyphRun};
use crate::error::{Error, ErrorCode};
use crate::ir::FontSynthesis;
use crate::text::{FontId, FontInstance, ShapedGlyph, Variation};

#[derive(Clone)]
pub(crate) struct PackedGlyphRun {
    font: u32,
    fill: u32,
    synthesis: FontSynthesis,
    size: f32,
    x: f32,
    baseline: f32,
    text: Range<u32>,
    glyphs: Range<u32>,
}

impl PackedGlyphRun {
    pub(crate) fn font_index(&self) -> usize {
        self.font as usize
    }
}

#[derive(Clone, Copy)]
pub(crate) struct GlyphRunRef<'a> {
    pub(crate) font: &'a FontInstance,
    pub(crate) synthesis: FontSynthesis,
    pub(crate) size: f32,
    pub(crate) x: f32,
    pub(crate) baseline: f32,
    pub(crate) fill: Fill,
    pub(crate) text: &'a str,
    pub(crate) glyphs: &'a [ShapedGlyph],
}

impl GlyphRun {
    pub(crate) fn as_ref(&self) -> GlyphRunRef<'_> {
        GlyphRunRef {
            font: &self.font,
            synthesis: self.synthesis,
            size: self.size,
            x: self.x,
            baseline: self.baseline,
            fill: self.fill,
            text: &self.text,
            glyphs: &self.glyphs,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct PageGlyphs {
    text: String,
    glyphs: Vec<ShapedGlyph>,
    fonts: Vec<FontInstance>,
    font_ids: HashMap<FontInstance, u32>,
    fills: Vec<Fill>,
    fill_ids: HashMap<[u32; 4], u32>,
    last_static_font: Option<(FontId, u32)>,
    last_fill: Option<([u32; 4], u32)>,
}

/// Threshold below which linear scan beats HashMap hashing and allocation.
const LINEAR_INTERN_LIMIT: usize = 16;

impl PageGlyphs {
    #[cfg(feature = "viewer")]
    pub(crate) fn prepare_for_preview(&mut self) -> usize {
        // Interning is finished. Drawing only needs the indexed resources.
        self.font_ids = HashMap::new();
        self.fill_ids = HashMap::new();
        self.text.shrink_to_fit();
        self.glyphs.shrink_to_fit();
        self.fonts.shrink_to_fit();
        self.fills.shrink_to_fit();
        self.text
            .capacity()
            .saturating_add(
                self.glyphs
                    .capacity()
                    .saturating_mul(size_of::<ShapedGlyph>()),
            )
            .saturating_add(
                self.fonts
                    .capacity()
                    .saturating_mul(size_of::<FontInstance>()),
            )
            .saturating_add(self.fills.capacity().saturating_mul(size_of::<Fill>()))
    }

    /// Writes a glyph run directly into this page's arenas without intermediate
    /// `String`, `Vec<ShapedGlyph>`, or `Vec<GlyphRun>` heap allocations.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_run_with(
        &mut self,
        font_id: FontId,
        variation: &Variation,
        synthesis: FontSynthesis,
        size: f32,
        x: f32,
        baseline: f32,
        fill: Fill,
        text_slice: &str,
        append_char: Option<char>,
        glyph_cap: usize,
        write_glyphs: impl FnOnce(&mut Vec<ShapedGlyph>, usize) -> Result<(), Error>,
    ) -> Result<Option<PackedGlyphRun>, Error> {
        let glyph_start = self.glyphs.len();
        self.glyphs.reserve(glyph_cap);
        if let Err(error) = write_glyphs(&mut self.glyphs, glyph_start) {
            self.glyphs.truncate(glyph_start);
            return Err(error);
        }
        let glyph_len = self.glyphs.len() - glyph_start;
        if glyph_len == 0 {
            return Ok(None);
        }
        let text_len = text_slice.len() + append_char.map_or(0, char::len_utf8);
        let text = match arena_range(self.text.len(), text_len) {
            Ok(range) => range,
            Err(error) => {
                self.glyphs.truncate(glyph_start);
                return Err(error);
            }
        };
        let glyphs = match arena_range(glyph_start, glyph_len) {
            Ok(range) => range,
            Err(error) => {
                self.glyphs.truncate(glyph_start);
                return Err(error);
            }
        };
        let font = match self.intern_font_ref(font_id, variation) {
            Ok(font) => font,
            Err(error) => {
                self.glyphs.truncate(glyph_start);
                return Err(error);
            }
        };
        let fill = match self.intern_fill(fill) {
            Ok(fill) => fill,
            Err(error) => {
                self.glyphs.truncate(glyph_start);
                return Err(error);
            }
        };
        self.text.push_str(text_slice);
        if let Some(ch) = append_char {
            self.text.push(ch);
        }
        Ok(Some(PackedGlyphRun {
            font,
            fill,
            synthesis,
            size,
            x,
            baseline,
            text,
            glyphs,
        }))
    }

    /// Takes the space at the `left` and the `right` out of `run`, whose
    /// glyphs stay where they are.
    pub(crate) fn trim(&mut self, run: &mut PackedGlyphRun, left: f32, right: f32) {
        let glyphs = run.glyphs.start as usize..run.glyphs.end as usize;
        let Some(glyphs) = self.glyphs.get_mut(glyphs).filter(|_| run.size > 0.0) else {
            return;
        };
        if let Some(first) = glyphs.first_mut() {
            run.x += left;
            first.x_offset -= left / run.size;
            first.advance -= left / run.size;
        }
        if let Some(last) = glyphs.last_mut() {
            last.advance -= right / run.size;
        }
    }

    pub(crate) fn get(&self, run: &PackedGlyphRun) -> GlyphRunRef<'_> {
        GlyphRunRef {
            font: &self.fonts[run.font_index()],
            synthesis: run.synthesis,
            size: run.size,
            x: run.x,
            baseline: run.baseline,
            fill: self.fills[run.fill as usize],
            text: &self.text[run.text.start as usize..run.text.end as usize],
            glyphs: &self.glyphs[run.glyphs.start as usize..run.glyphs.end as usize],
        }
    }

    /// Keep the common page allocation and release unusually large arenas.
    pub(crate) fn recycle(mut self) -> Self {
        const GLYPH_CAPACITY: usize = 16_384;
        const RESOURCE_CAPACITY: usize = 256;
        if self.glyphs.capacity() > GLYPH_CAPACITY
            || self.text.capacity() > GLYPH_CAPACITY * 4
            || self.fonts.capacity() > RESOURCE_CAPACITY
            || self.font_ids.capacity() > RESOURCE_CAPACITY
            || self.fills.capacity() > RESOURCE_CAPACITY
            || self.fill_ids.capacity() > RESOURCE_CAPACITY
        {
            return Self::default();
        }
        self.text.clear();
        self.glyphs.clear();
        self.fonts.clear();
        self.font_ids.clear();
        self.fills.clear();
        self.fill_ids.clear();
        self.last_static_font = None;
        self.last_fill = None;
        self
    }

    /// Brings a cached region's arenas into this page by reference and appends
    /// relocated copies of its display items into `dest`.
    pub(crate) fn append_ref(
        &mut self,
        other: &Self,
        src_items: &[DisplayItem],
        dest_items: &mut Vec<DisplayItem>,
    ) -> Result<(), Error> {
        let text = arena_range(self.text.len(), other.text.len())?;
        let glyphs = arena_range(self.glyphs.len(), other.glyphs.len())?;
        let fonts = other
            .fonts
            .iter()
            .map(|font| self.intern_font_ref(font.id, &font.variation))
            .collect::<Result<Vec<_>, _>>()?;
        let fills = other
            .fills
            .iter()
            .map(|&fill| self.intern_fill(fill))
            .collect::<Result<Vec<_>, _>>()?;
        dest_items.reserve(src_items.len());
        for item in src_items {
            let mut cloned = item.clone();
            if let DisplayItem::Glyphs(run) = &mut cloned {
                run.font = fonts[run.font_index()];
                run.fill = fills[run.fill as usize];
                run.text = text.start + run.text.start..text.start + run.text.end;
                run.glyphs = glyphs.start + run.glyphs.start..glyphs.start + run.glyphs.end;
            }
            dest_items.push(cloned);
        }
        self.text.push_str(&other.text);
        self.glyphs.extend_from_slice(&other.glyphs);
        Ok(())
    }

    fn intern_font_ref(&mut self, id: FontId, variation: &Variation) -> Result<u32, Error> {
        let is_static = variation.values().is_empty();
        if is_static
            && let Some((last_id, last_index)) = self.last_static_font
            && last_id == id
        {
            return Ok(last_index);
        }
        let result = if self.font_ids.is_empty() {
            if let Some(index) = self
                .fonts
                .iter()
                .position(|existing| existing.id == id && existing.variation == *variation)
            {
                index as u32
            } else {
                let index = arena_index(self.fonts.len())?;
                let instance = FontInstance {
                    id,
                    variation: variation.clone(),
                };
                self.fonts.push(instance);
                if self.fonts.len() > LINEAR_INTERN_LIMIT {
                    self.font_ids.reserve(self.fonts.len());
                    for (i, existing) in self.fonts.iter().enumerate() {
                        self.font_ids.insert(existing.clone(), i as u32);
                    }
                }
                index
            }
        } else {
            let instance = FontInstance {
                id,
                variation: variation.clone(),
            };
            let index = arena_index(self.fonts.len())?;
            *self.font_ids.entry(instance).or_insert_with_key(|font| {
                self.fonts.push(font.clone());
                index
            })
        };
        if is_static {
            self.last_static_font = Some((id, result));
        }
        Ok(result)
    }

    fn intern_fill(&mut self, fill: Fill) -> Result<u32, Error> {
        let key = fill_key(fill);
        if let Some((last_key, last_index)) = self.last_fill
            && last_key == key
        {
            return Ok(last_index);
        }
        let result = if self.fill_ids.is_empty() {
            if let Some(index) = self
                .fills
                .iter()
                .position(|&existing| fill_key(existing) == key)
            {
                index as u32
            } else {
                let index = arena_index(self.fills.len())?;
                self.fills.push(fill);
                if self.fills.len() > LINEAR_INTERN_LIMIT {
                    self.fill_ids.reserve(self.fills.len());
                    for (i, &existing) in self.fills.iter().enumerate() {
                        self.fill_ids.insert(fill_key(existing), i as u32);
                    }
                }
                index
            }
        } else {
            let index = arena_index(self.fills.len())?;
            *self.fill_ids.entry(key).or_insert_with(|| {
                self.fills.push(fill);
                index
            })
        };
        self.last_fill = Some((key, result));
        Ok(result)
    }
}

fn fill_key(fill: Fill) -> [u32; 4] {
    [fill.r, fill.g, fill.b, fill.opacity].map(f32::to_bits)
}

fn arena_range(start: usize, len: usize) -> Result<Range<u32>, Error> {
    let end = start.checked_add(len).ok_or_else(arena_limit)?;
    Ok(arena_index(start)?..arena_index(end)?)
}

fn arena_index(index: usize) -> Result<u32, Error> {
    u32::try_from(index).map_err(|_| arena_limit())
}

fn arena_limit() -> Error {
    Error::new(
        ErrorCode::LimitExceeded,
        "page glyph resources exceed the display limit",
    )
}
