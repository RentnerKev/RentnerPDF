//! Font fallback per grapheme cluster: which font of a paragraph's fallback
//! chain ([`FontRegistry::font_chain`]) draws each grapheme.
//!
//! - The first font in the chain that covers the whole grapheme wins, so
//!   the result never depends on the text around it (deterministic).
//! - For a text variation sequence, first try fonts whose Unicode cmap
//!   supports the requested form. If none does, use the base character.
//! - Emoji presentation (UTS #51): a grapheme that is an emoji by default
//!   (`Emoji_Presentation`), or made one by U+FE0F, a keycap (U+20E3), a
//!   skin tone modifier, a tag sequence or a zero width joiner sequence,
//!   prefers color fonts (`COLR`, `CBDT`, `sbix`); every other
//!   grapheme, including one with U+FE0E, prefers fonts without color
//!   glyphs. SVG-only color fonts come last. They can supply outlines,
//!   but the PDF writer has no renderer for their SVG glyphs.
//! - A grapheme of only default-ignorable characters (joiners, variation
//!   selectors) stays in the current run.
//! - A grapheme no font covers takes the font that covers its base
//!   character, else the primary font, and draws `.notdef` for what is
//!   missing; those characters are reported (`MISSING_GLYPH`).

use super::fonts::{FontInstance, FontRegistry, GlyphColor};
use super::unicode::{self, is_default_ignorable};

const ZERO_WIDTH_JOINER: char = '\u{200D}';
const TEXT_PRESENTATION: char = '\u{FE0E}';
const EMOJI_PRESENTATION: char = '\u{FE0F}';
const COMBINING_KEYCAP: char = '\u{20E3}';
const TAGS: std::ops::RangeInclusive<char> = '\u{E0020}'..='\u{E007F}';

/// Selects fonts from one paragraph's fallback chain.
pub(super) struct Fallback<'a> {
    fonts: &'a FontRegistry,
    chain: &'a [FontInstance],
}

impl<'a> Fallback<'a> {
    /// `chain` must not be empty; its first font is the primary font.
    pub(super) fn new(fonts: &'a FontRegistry, chain: &'a [FontInstance]) -> Self {
        Self { fonts, chain }
    }

    /// Skip per-grapheme selection when the first candidate would win each
    /// grapheme. Non-text presentation and ignorable-only clusters still use
    /// the complete policy below.
    pub(super) fn primary_for_segment(&self, chars: &[char]) -> Option<&FontInstance> {
        let primary = self.chain.first()?;
        let primary_face = self.fonts.face(primary.id)?;
        if primary_face.color == GlyphColor::None {
            let mut required = [0_u64; 4];
            for &c in chars {
                if c <= '\u{00ff}' {
                    if c == '\u{00ad}' {
                        return None;
                    }
                    // Within Latin-1, all characters have text presentation and
                    // only U+00AD is default-ignorable.
                    let index = c as usize;
                    required[index / 64] |= 1_u64 << (index % 64);
                } else if c < '\u{FE00}'
                    && c != ZERO_WIDTH_JOINER
                    && c != COMBINING_KEYCAP
                    && !is_default_ignorable(c)
                    && !unicode::has_emoji_presentation(c)
                    && !unicode::is_regional_indicator(c)
                    && primary_face.covers_char(c)
                {
                    // BMP non-emoji, non-ignorable, non-selector characters
                    // (e.g. `€`, typographic dashes/quotes) always prefer the
                    // primary non-color font when covered.
                } else {
                    return None;
                }
            }
            if required
                .into_iter()
                .zip(primary_face.latin1_coverage)
                .all(|(used, covered)| used & !covered == 0)
            {
                return Some(primary);
            }
        }
        None
    }

    /// The index in the chain of the font that draws `grapheme`; `current`
    /// is the font of the run the grapheme would continue. Characters no
    /// font of the chain covers are appended to `missing`.
    pub(super) fn select(
        &self,
        grapheme: &[char],
        current: Option<usize>,
        missing: &mut Vec<char>,
    ) -> usize {
        let Some(base_index) = grapheme.iter().position(|&c| !is_default_ignorable(c)) else {
            return current.unwrap_or(0);
        };
        let base = grapheme[base_index];
        let rest = &grapheme[base_index + 1..];
        let colors = if is_emoji_presentation(grapheme) {
            [GlyphColor::Supported, GlyphColor::None, GlyphColor::SvgOnly]
        } else {
            [GlyphColor::None, GlyphColor::Supported, GlyphColor::SvgOnly]
        };
        // VS15 and VS16 go through the emoji presentation policy instead.
        let selector = rest
            .first()
            .copied()
            .filter(|c| matches!(c, '\u{FE00}'..='\u{FE0D}' | '\u{E0100}'..='\u{E01EF}'));
        let covering = |color: GlyphColor, selector: Option<char>| {
            self.chain.iter().position(|instance| {
                self.fonts.face(instance.id).is_some_and(|face| {
                    face.color == color
                        && match selector {
                            Some(selector) => face.covers_variant(base, selector),
                            None => face.covers_char(base),
                        }
                        && face.covers(rest)
                })
            })
        };
        let preferred = |selector| {
            colors
                .into_iter()
                .find_map(|color| covering(color, selector))
        };
        if let Some(index) = selector
            .and_then(|selector| preferred(Some(selector)))
            .or_else(|| preferred(None))
        {
            return index;
        }
        // No font covers the whole grapheme: the base character decides.
        let index = self
            .chain
            .iter()
            .position(|instance| {
                self.fonts
                    .face(instance.id)
                    .is_some_and(|face| face.covers_char(base))
            })
            .unwrap_or(0);
        if let Some(face) = self
            .chain
            .get(index)
            .and_then(|instance| self.fonts.face(instance.id))
        {
            if !face.covers_char(base) {
                missing.push(base);
            }
            missing.extend(
                rest.iter()
                    .copied()
                    .filter(|&c| !is_default_ignorable(c) && !face.covers_char(c)),
            );
        }
        index
    }
}

/// Whether a grapheme is displayed as an emoji (UTS #51, simplified to
/// what decides the font): U+FE0E forces text, U+FE0F, a keycap, a skin tone
/// modifier, tags and joined emoji force emoji, otherwise the first
/// character's `Emoji_Presentation` property decides.
fn is_emoji_presentation(grapheme: &[char]) -> bool {
    if grapheme.iter().all(char::is_ascii) || grapheme.contains(&TEXT_PRESENTATION) {
        return false;
    }
    if grapheme.iter().enumerate().any(|(index, &c)| {
        c == EMOJI_PRESENTATION
            || c == COMBINING_KEYCAP
            || TAGS.contains(&c)
            || (index > 0 && (joins_emoji(grapheme, index) || unicode::is_emoji_modifier(c)))
    }) {
        return true;
    }
    grapheme
        .first()
        .is_some_and(|&c| unicode::has_emoji_presentation(c) || unicode::is_regional_indicator(c))
}

/// Whether the character at `index` is a zero width joiner of an emoji
/// sequence: it joins two characters, one of them an emoji element. A
/// joiner after a digit or in an Indic conjunct joins no emoji.
fn joins_emoji(grapheme: &[char], index: usize) -> bool {
    let is_emoji_element = |c: char| {
        c == EMOJI_PRESENTATION
            || unicode::has_emoji_presentation(c)
            || unicode::is_emoji_modifier(c)
            || unicode::is_regional_indicator(c)
    };
    let (Some(&before), Some(&after)) = (
        index.checked_sub(1).and_then(|before| grapheme.get(before)),
        grapheme.get(index + 1),
    ) else {
        return false;
    };
    grapheme[index] == ZERO_WIDTH_JOINER && (is_emoji_element(before) || is_emoji_element(after))
}

#[cfg(test)]
mod tests {
    use super::is_emoji_presentation;

    fn emoji(text: &str) -> bool {
        is_emoji_presentation(&text.chars().collect::<Vec<_>>())
    }

    #[test]
    fn emoji_presentation_follows_uts_51() {
        assert!(emoji("😀"));
        assert!(emoji("🇩🇪"));
        assert!(emoji("👍🏽"));
        assert!(emoji("👩‍💻"));
        assert!(emoji("1\u{FE0F}\u{20E3}"));
        assert!(emoji("❤\u{FE0F}"));
        // Text presentation by default or by U+FE0E.
        assert!(!emoji("❤"));
        assert!(!emoji("😀\u{FE0E}"));
        assert!(!emoji("1"));
        assert!(!emoji("A"));
        assert!(!emoji("©"));
    }

    #[test]
    fn only_joiners_between_emoji_force_emoji_presentation() {
        // Joined emoji, also without U+FE0F after a text-default emoji.
        assert!(emoji("🏳\u{200D}🌈"));
        assert!(emoji("❤\u{200D}🔥"));
        assert!(emoji("🏳\u{FE0F}\u{200D}⚧\u{FE0F}"));
        // A joiner that joins no emoji, or nothing.
        assert!(!emoji("1\u{200D}"));
        assert!(!emoji("#\u{200D}"));
        assert!(!emoji("❤\u{200D}"));
        assert!(!emoji("क्\u{200D}ष"));
    }
}
