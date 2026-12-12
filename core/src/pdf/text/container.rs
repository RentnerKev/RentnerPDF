//! The PDF fonts of one font: a CID font for the glyphs with outlines and Type 3 fonts for
//! the glyphs that are drawn in colour.

use std::collections::HashMap;

use crate::hash::FxHashMap;

use super::cid::CidFont;
use super::font::Font;
use super::type3::{ColoredGlyph, Type3Font, Type3FontMapper};
use super::{FontIdentifier, PdfGlyph, drawing};
use crate::pdf::surface::Location;

/// All PDF fonts that belong to a font.
pub(crate) struct FontContainer {
    font: Font,
    pure_cid: bool,
    type3_mapper: Type3FontMapper,
    cid_font: CidFont,
    cid_cache: FxHashMap<u32, (FontIdentifier, PdfGlyph)>,
    type3_cache: HashMap<ColoredGlyph, (FontIdentifier, PdfGlyph)>,
}

impl FontContainer {
    pub(crate) fn new(font: Font) -> Self {
        let pure_cid = font.is_pure_cid();
        Self {
            pure_cid,
            font: font.clone(),
            type3_mapper: Type3FontMapper::new(font.clone()),
            cid_font: CidFont::new(font),
            cid_cache: FxHashMap::default(),
            type3_cache: HashMap::new(),
        }
    }

    /// Whether every glyph of the font is a CID glyph.
    #[inline]
    pub(crate) fn is_pure_cid(&self) -> bool {
        self.pure_cid
    }

    pub(crate) fn type3_mapper(&self) -> &Type3FontMapper {
        &self.type3_mapper
    }

    pub(crate) fn cid_font(&self) -> &CidFont {
        &self.cid_font
    }

    #[inline]
    pub(crate) fn cid_font_mut(&mut self) -> &mut CidFont {
        &mut self.cid_font
    }

    /// The PDF font of a glyph that was added before.
    #[inline]
    pub(crate) fn font_identifier(&self, glyph: ColoredGlyph) -> Option<FontIdentifier> {
        if self.pure_cid {
            return Some(self.cid_font.identifier());
        }
        let (identifier, _) = self
            .cid_cache
            .get(&glyph.glyph_id.to_u32())
            .or_else(|| self.type3_cache.get(&glyph))?;
        Some(identifier.clone())
    }

    #[inline]
    pub(crate) fn get_from_identifier_mut(
        &mut self,
        identifier: &FontIdentifier,
    ) -> Option<PdfFontMut<'_>> {
        match identifier {
            FontIdentifier::Cid(_) => Some(PdfFontMut::Cid(&mut self.cid_font)),
            FontIdentifier::Type3(_) => self
                .type3_mapper
                .font_mut_from_id(identifier)
                .map(PdfFontMut::Type3),
        }
    }

    #[inline]
    pub(crate) fn get_from_identifier(&self, identifier: &FontIdentifier) -> Option<PdfFont<'_>> {
        match identifier {
            FontIdentifier::Cid(_) => Some(PdfFont::Cid(&self.cid_font)),
            FontIdentifier::Type3(_) => self
                .type3_mapper
                .font_from_id(identifier)
                .map(PdfFont::Type3),
        }
    }

    /// Adds a glyph if it is new; returns its PDF font and its code there.
    #[inline]
    pub(crate) fn add_glyph(&mut self, glyph: ColoredGlyph) -> (FontIdentifier, PdfGlyph) {
        if self.pure_cid {
            let cid = self.cid_font.add_glyph(glyph.glyph_id);
            return (self.cid_font.identifier(), PdfGlyph::Cid(cid));
        }
        if let Some(known) = self
            .cid_cache
            .get(&glyph.glyph_id.to_u32())
            .or_else(|| self.type3_cache.get(&glyph))
        {
            return known.clone();
        }
        if drawing::should_outline(&self.font, glyph.glyph_id) {
            let cid = self.cid_font.add_glyph(glyph.glyph_id);
            let entry = (self.cid_font.identifier(), PdfGlyph::Cid(cid));
            self.cid_cache
                .insert(glyph.glyph_id.to_u32(), entry.clone());
            entry
        } else {
            let (identifier, code) = self.type3_mapper.add_glyph(glyph);
            let entry = (identifier, PdfGlyph::Type3(code));
            self.type3_cache.insert(glyph, entry.clone());
            entry
        }
    }
}

/// A PDF font, to read from.
#[derive(Clone, Copy)]
pub(crate) enum PdfFont<'a> {
    Cid(&'a CidFont),
    Type3(&'a Type3Font),
}

impl PdfFont<'_> {
    /// The units per em of the PDF font: 1000 for CID fonts, those of the font for Type 3.
    pub(crate) fn units_per_em(&self) -> f32 {
        match self {
            Self::Cid(font) => font.units_per_em(),
            Self::Type3(font) => font.units_per_em(),
        }
    }

    pub(crate) fn font(&self) -> Font {
        match self {
            Self::Cid(font) => font.font(),
            Self::Type3(font) => font.font(),
        }
    }

    /// The code of a glyph in the PDF font.
    pub(crate) fn get_gid(&self, glyph: ColoredGlyph) -> Option<PdfGlyph> {
        match self {
            Self::Cid(font) => font.get_cid(glyph.glyph_id).map(PdfGlyph::Cid),
            Self::Type3(font) => font.get_gid(&glyph).map(PdfGlyph::Type3),
        }
    }

    /// Whether glyphs are always filled: Type 3 glyphs are drawn by their procedures.
    pub(crate) fn force_fill(&self) -> bool {
        matches!(self, Self::Type3(_))
    }
}

/// A PDF font, to write the text of glyphs to.
pub(crate) enum PdfFontMut<'a> {
    Cid(&'a mut CidFont),
    Type3(&'a mut Type3Font),
}

impl PdfFontMut<'_> {
    pub(crate) fn get_codepoints(&self, glyph: PdfGlyph) -> Option<&str> {
        match (self, glyph) {
            (Self::Cid(font), PdfGlyph::Cid(cid)) => font.get_codepoints(cid),
            (Self::Type3(font), PdfGlyph::Type3(code)) => font.get_codepoints(code),
            _ => None,
        }
    }

    pub(crate) fn set_codepoints(
        &mut self,
        glyph: PdfGlyph,
        text: String,
        location: Option<Location>,
    ) {
        match (self, glyph) {
            (Self::Cid(font), PdfGlyph::Cid(cid)) => font.set_codepoints(cid, text, location),
            (Self::Type3(font), PdfGlyph::Type3(code)) => font.set_codepoints(code, text, location),
            _ => {}
        }
    }
}
