//! Text analysis for option B: bidi levels, scripts, graphemes, emoji and
//! line break opportunities, per character.

use icu_properties::props::{
    EmojiModifier, EmojiPresentation, ExtendedPictographic, RegionalIndicator, Script,
};
use icu_properties::{CodePointMapData, CodePointSetData, PropertyNamesShortBorrowed};
use icu_segmenter::GraphemeClusterSegmenter;
use icu_segmenter::LineSegmenter;
use icu_segmenter::options::LineBreakOptions;
use unicode_bidi::{BidiInfo, Level};

/// Per-character analysis; every vector has one entry per `char`.
#[derive(Default)]
pub(super) struct TextAnalysis {
    pub base_level: u8,
    /// Byte offset of each character, plus `text.len()` as sentinel.
    pub offsets: Vec<usize>,
    pub levels: Vec<u8>,
    /// Resolved ISO 15924 tag (Common/Inherited take their neighbor's script).
    pub scripts: Vec<[u8; 4]>,
    pub grapheme_start: Vec<bool>,
    /// UAX #14 soft wrap opportunity before the character.
    pub break_before: Vec<bool>,
    /// The character starts an emoji-presentation grapheme.
    pub emoji_start: Vec<bool>,
}

const COMMON: [u8; 4] = *b"Zyyy";
const INHERITED: [u8; 4] = *b"Zinh";
const UNKNOWN: [u8; 4] = *b"Zzzz";

fn script_tag(c: char) -> [u8; 4] {
    let script = CodePointMapData::<Script>::new().get(c);
    PropertyNamesShortBorrowed::<Script>::new()
        .get_locale_script(script)
        .and_then(|tag| tag.as_str().as_bytes().try_into().ok())
        .unwrap_or(UNKNOWN)
}

fn line_segmenter() -> icu_segmenter::LineSegmenterBorrowed<'static> {
    #[cfg(feature = "complex-scripts")]
    {
        LineSegmenter::new_dictionary(LineBreakOptions::default())
    }
    #[cfg(not(feature = "complex-scripts"))]
    {
        LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default())
    }
}

impl TextAnalysis {
    pub fn analyze(&mut self, text: &str, rtl: Option<bool>) {
        self.offsets.clear();
        self.offsets
            .extend(text.char_indices().map(|(offset, _)| offset));
        let count = self.offsets.len();
        self.offsets.push(text.len());

        // Bidi (UAX #9): unicode-bidi resolves levels per byte.
        let default_level = rtl.map(|rtl| if rtl { Level::rtl() } else { Level::ltr() });
        let bidi = BidiInfo::new(text, default_level);
        self.base_level = bidi
            .paragraphs
            .first()
            .map_or(0, |paragraph| paragraph.level.number());
        self.levels.clear();
        self.levels.extend(
            self.offsets[..count]
                .iter()
                .map(|&offset| bidi.levels[offset].number()),
        );

        // Scripts (UAX #24), with Common/Inherited resolved from context.
        self.scripts.clear();
        self.scripts.extend(text.chars().map(script_tag));
        let first_real = self
            .scripts
            .iter()
            .copied()
            .find(|tag| ![COMMON, INHERITED, UNKNOWN].contains(tag))
            .unwrap_or(COMMON);
        let mut previous = first_real;
        for tag in &mut self.scripts {
            if [COMMON, INHERITED, UNKNOWN].contains(tag) {
                *tag = previous;
            } else {
                previous = *tag;
            }
        }

        // Graphemes (UAX #29) and line break opportunities (UAX #14).
        self.grapheme_start.clear();
        self.grapheme_start.resize(count, false);
        for boundary in GraphemeClusterSegmenter::new().segment_str(text) {
            if let Ok(index) = self.offsets[..count].binary_search(&boundary) {
                self.grapheme_start[index] = true;
            }
        }
        self.break_before.clear();
        self.break_before.resize(count, false);
        for boundary in line_segmenter().segment_str(text) {
            if boundary == 0 {
                continue;
            }
            if let Ok(index) = self.offsets[..count].binary_search(&boundary) {
                self.break_before[index] = true;
            }
        }

        // Emoji presentation (UTS #51), decided per grapheme.
        self.emoji_start.clear();
        self.emoji_start.resize(count, false);
        let chars: Vec<char> = text.chars().collect();
        let mut start = 0;
        while start < count {
            let mut end = start + 1;
            while end < count && !self.grapheme_start[end] {
                end += 1;
            }
            self.emoji_start[start] = is_emoji_grapheme(&chars[start..end]);
            start = end;
        }
    }
}

fn is_emoji_grapheme(chars: &[char]) -> bool {
    let Some(&first) = chars.first() else {
        return false;
    };
    if CodePointSetData::new::<RegionalIndicator>().contains(first) {
        return true;
    }
    if !CodePointSetData::new::<ExtendedPictographic>().contains(first) {
        return false;
    }
    CodePointSetData::new::<EmojiPresentation>().contains(first)
        || chars.iter().any(|&c| {
            c == '\u{FE0F}'
                || c == '\u{200D}'
                || CodePointSetData::new::<EmojiModifier>().contains(c)
        })
}

/// Characters that never decide font coverage (joiners, variation selectors, tags).
pub(super) fn is_coverage_neutral(c: char) -> bool {
    matches!(c, '\u{200C}' | '\u{200D}' | '\u{FE00}'..='\u{FE0F}' | '\u{E0020}'..='\u{E007F}')
        || ('\u{E0100}'..='\u{E01EF}').contains(&c)
}
