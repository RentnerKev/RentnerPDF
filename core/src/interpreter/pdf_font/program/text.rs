//! The text that the tables of a font program state for its glyphs.

use super::{CmapPlatform, CmapSubtable, FontProgram};
use crate::hash::FxHashMap;
use crate::interpreter::pdf_font::{BfString, GlyphId, glyph_name_to_unicode};

/// The text of the glyphs of a program: what their names stand for, otherwise the character
/// that the Unicode `cmap` subtable maps to them.
///
/// Names come first because programs that produce subsets keep them, but some write a `cmap`
/// that maps the codes of the PDF font as if they were Unicode.
pub(super) struct GlyphTexts(FxHashMap<GlyphId, BfString>);

impl GlyphTexts {
    pub(super) fn new(program: &FontProgram) -> Self {
        let mut texts = FxHashMap::default();
        program.for_each_name(|glyph, name| {
            if let Some(text) = glyph_name_to_unicode(name, false).filter(is_text) {
                texts.insert(GlyphId::new(glyph), text);
            }
        });

        let subtables = program.cmap_subtables();
        let unicode = subtables
            .iter()
            .filter_map(|subtable| Some((unicode_rank(subtable)?, subtable)))
            .min_by_key(|&(rank, _)| rank);
        if let Some((_, subtable)) = unicode {
            // The first of several characters with the same glyph is the common one, such as
            // the space before the no-break space.
            for c in ('\0'..='\u{FFFF}').filter(|&c| is_text_char(c)) {
                if let Some(glyph) = subtable.map(u32::from(c)) {
                    texts.entry(glyph).or_insert(BfString::Char(c));
                }
            }
        }

        Self(texts)
    }

    pub(super) fn get(&self, glyph: GlyphId) -> Option<&BfString> {
        self.0.get(&glyph)
    }
}

/// The preference among the subtables that map Unicode; the best is 0.
///
/// Symbol and Macintosh subtables map character codes of the font, which say nothing about
/// the text in the subset fonts of PDFs.
fn unicode_rank(subtable: &CmapSubtable<'_>) -> Option<u8> {
    match (subtable.platform(), subtable.encoding_id()) {
        (CmapPlatform::Windows, 1) => Some(0),
        (CmapPlatform::Windows, 10) => Some(1),
        (CmapPlatform::Unicode, _) => Some(2),
        _ => None,
    }
}

fn is_text(text: &BfString) -> bool {
    match text {
        BfString::Char(c) => is_text_char(*c),
        BfString::String(text) => text.chars().all(is_text_char),
    }
}

/// Control characters, private use and noncharacters do not tell what a glyph shows.
fn is_text_char(c: char) -> bool {
    !c.is_control()
        && !matches!(
            c,
            '\u{E000}'..='\u{F8FF}'
                | '\u{FDD0}'..='\u{FDEF}'
                | '\u{FFF0}'..='\u{FFFF}'
                | '\u{F0000}'..
        )
}
