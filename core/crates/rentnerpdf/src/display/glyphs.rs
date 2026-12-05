//! Glyph data shared by the display items of one physical page.

use std::collections::HashMap;
use std::ops::Range;

use super::{DisplayItem, Fill, GlyphRun};
use crate::error::{Error, ErrorCode};
use crate::ir::FontSynthesis;
use crate::text::{FontInstance, ShapedGlyph};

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
}

impl PageGlyphs {
    pub(crate) fn push(&mut self, run: GlyphRun) -> Result<PackedGlyphRun, Error> {
        let text = arena_range(self.text.len(), run.text.len())?;
        let glyphs = arena_range(self.glyphs.len(), run.glyphs.len())?;
        let font = self.intern_font(run.font)?;
        let fill = self.intern_fill(run.fill)?;
        self.text.push_str(&run.text);
        self.glyphs.extend(run.glyphs);
        Ok(PackedGlyphRun {
            font,
            fill,
            synthesis: run.synthesis,
            size: run.size,
            x: run.x,
            baseline: run.baseline,
            text,
            glyphs,
        })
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
        self
    }

    /// Brings a region's arenas into this page and relocates its display items
    /// without changing their order or the ranges inside the individual runs.
    pub(crate) fn append(&mut self, other: Self, items: &mut [DisplayItem]) -> Result<(), Error> {
        let text = arena_range(self.text.len(), other.text.len())?;
        let glyphs = arena_range(self.glyphs.len(), other.glyphs.len())?;
        let fonts = other
            .fonts
            .into_iter()
            .map(|font| self.intern_font(font))
            .collect::<Result<Vec<_>, _>>()?;
        let fills = other
            .fills
            .into_iter()
            .map(|fill| self.intern_fill(fill))
            .collect::<Result<Vec<_>, _>>()?;
        for item in items {
            if let DisplayItem::Glyphs(run) = item {
                run.font = fonts[run.font_index()];
                run.fill = fills[run.fill as usize];
                // Every resource end in the region is at most the length
                // checked above, so adding the respective start fits in u32.
                run.text = text.start + run.text.start..text.start + run.text.end;
                run.glyphs = glyphs.start + run.glyphs.start..glyphs.start + run.glyphs.end;
            }
        }
        self.text.push_str(&other.text);
        self.glyphs.extend(other.glyphs);
        Ok(())
    }

    fn intern_font(&mut self, font: FontInstance) -> Result<u32, Error> {
        if self.fonts.first() == Some(&font) {
            return Ok(0);
        }
        let index = arena_index(self.fonts.len())?;
        Ok(*self.font_ids.entry(font).or_insert_with_key(|font| {
            self.fonts.push(font.clone());
            index
        }))
    }

    fn intern_fill(&mut self, fill: Fill) -> Result<u32, Error> {
        let key = fill_key(fill);
        if self
            .fills
            .first()
            .is_some_and(|&first| fill_key(first) == key)
        {
            return Ok(0);
        }
        let index = arena_index(self.fills.len())?;
        Ok(*self.fill_ids.entry(key).or_insert_with(|| {
            self.fills.push(fill);
            index
        }))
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
