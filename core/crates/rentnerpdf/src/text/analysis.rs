//! Per-character text analysis: bidi levels (UAX #9), scripts (UAX #24),
//! grapheme clusters (UAX #29) and line break opportunities (UAX #14).
//!
//! Line breaking uses ICU4X's rule-based segmenter. With the
//! `line-break-dictionaries` feature (on by default, so native and
//! WebAssembly builds break alike) Thai, Lao, Khmer and Myanmar text, which
//! has no spaces between words, breaks between words found in ICU's
//! dictionaries; without it, those scripts break at spaces only (D-04: the
//! dictionaries add about 1.8 MB to a build).

use std::ops::Range;
#[cfg(feature = "line-break-dictionaries")]
use std::sync::LazyLock;

use super::bidi::resolve_levels;
use super::style::TextDirection;
use icu_properties::props::{
    DefaultIgnorableCodePoint, GeneralCategory, GeneralCategoryGroup, Script,
};
use icu_properties::{CodePointMapData, CodePointSetData, PropertyNamesShortBorrowed};
#[cfg(feature = "line-break-dictionaries")]
use icu_segmenter::LineSegmenterBorrowed;
use icu_segmenter::options::LineBreakOptions;
use icu_segmenter::{GraphemeClusterSegmenter, LineSegmenter};

// The compiled-data segmenter borrows static ICU tables and is Send + Sync.
#[cfg(feature = "line-break-dictionaries")]
static DICTIONARY_LINE_SEGMENTER: LazyLock<LineSegmenterBorrowed<'static>> =
    LazyLock::new(|| LineSegmenter::new_dictionary(LineBreakOptions::default()));

/// ISO 15924 tag of a script, for example `Latn`.
pub(crate) type ScriptTag = [u8; 4];

pub(crate) const COMMON: ScriptTag = *b"Zyyy";
const INHERITED: ScriptTag = *b"Zinh";
const UNKNOWN: ScriptTag = *b"Zzzz";

/// A bidi paragraph: forced breaks (`\n`) separate them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BidiParagraph {
    /// Byte range in the text, including the closing `\n`.
    pub(crate) text: Range<usize>,
    /// Paragraph embedding level; odd is right-to-left.
    pub(crate) level: u8,
}

/// Analysis of one text; every per-character vector has one entry per `char`.
/// The vectors are reused between paragraphs.
#[derive(Default)]
pub(crate) struct Analysis {
    pub(crate) chars: Vec<char>,
    /// Byte offset of each character, plus the text length as sentinel.
    pub(crate) offsets: Vec<usize>,
    pub(crate) levels: Vec<u8>,
    /// Resolved script; Common and Inherited characters take their
    /// neighbor's script.
    pub(crate) scripts: Vec<ScriptTag>,
    pub(crate) grapheme_start: Vec<bool>,
    /// UAX #14 soft wrap opportunity before the character; the mandatory
    /// break after a forced break is not one.
    pub(crate) break_before: Vec<bool>,
    pub(crate) paragraphs: Vec<BidiParagraph>,
}

impl Analysis {
    pub(crate) fn analyze(&mut self, text: &str, direction: TextDirection) {
        self.chars.clear();
        self.offsets.clear();
        for (offset, c) in text.char_indices() {
            self.chars.push(c);
            self.offsets.push(offset);
        }
        self.offsets.push(text.len());
        self.analyze_bidi(direction);
        self.analyze_scripts();
        self.analyze_boundaries(text);
    }

    /// Index of the character starting at byte `offset`, if any.
    pub(crate) fn char_at(&self, offset: usize) -> Option<usize> {
        self.offsets[..self.chars.len()].binary_search(&offset).ok()
    }

    /// A break between Han or kana letters can also take extra space.
    /// Require the preceding cluster to contain its entire last grapheme.
    pub(super) fn cjk_gap_before(&self, index: usize, previous_text_start: usize) -> bool {
        if index == 0
            || !matches!(&self.scripts[index], b"Hani" | b"Hira" | b"Kana")
            || !self.break_before[index]
            || !self.grapheme_start[index]
            || self.levels[index] % 2 == 1
            || self.levels[index - 1] != self.levels[index]
        {
            return false;
        }
        let Some(previous) = self.grapheme_start[..index]
            .iter()
            .rposition(|&start| start)
        else {
            return false;
        };
        let scripts = CodePointMapData::<Script>::new();
        let categories = CodePointMapData::<GeneralCategory>::new();
        let letter = |c| {
            matches!(
                scripts.get(c),
                Script::Han | Script::Hiragana | Script::Katakana
            ) && categories.get(c) == GeneralCategory::OtherLetter
        };
        self.offsets[previous] >= previous_text_start
            && letter(self.chars[index])
            && letter(self.chars[previous])
            && self.chars[previous + 1..index]
                .iter()
                .all(|&c| GeneralCategoryGroup::Mark.contains(categories.get(c)))
    }

    fn analyze_bidi(&mut self, direction: TextDirection) {
        let paragraphs = resolve_levels(&self.chars, direction, &mut self.levels);
        self.paragraphs.clear();
        self.paragraphs
            .extend(paragraphs.into_iter().map(|(chars, level)| BidiParagraph {
                text: self.offsets[chars.start]..self.offsets[chars.end],
                level,
            }));
    }

    fn analyze_scripts(&mut self) {
        let scripts = CodePointMapData::<Script>::new();
        let names = PropertyNamesShortBorrowed::<Script>::new();
        self.scripts.clear();
        self.scripts.extend(self.chars.iter().map(|&c| {
            names
                .get_locale_script(scripts.get(c))
                .and_then(|tag| tag.as_str().as_bytes().try_into().ok())
                .unwrap_or(UNKNOWN)
        }));
        // Common, Inherited and Unknown characters take the previous script;
        // leading ones take the first real script of the text.
        let is_real = |tag: &ScriptTag| ![COMMON, INHERITED, UNKNOWN].contains(tag);
        let mut previous = self.scripts.iter().copied().find(is_real).unwrap_or(COMMON);
        for tag in &mut self.scripts {
            if is_real(tag) {
                previous = *tag;
            } else {
                *tag = previous;
            }
        }
    }

    fn analyze_boundaries(&mut self, text: &str) {
        let count = self.chars.len();
        let offsets = &self.offsets[..count];
        self.grapheme_start.clear();
        self.grapheme_start.resize(count, false);
        for index in boundary_chars(offsets, GraphemeClusterSegmenter::new().segment_str(text)) {
            self.grapheme_start[index] = true;
        }
        self.break_before.clear();
        self.break_before.resize(count, false);
        // Only soft wrap opportunities: the boundary after a forced break is
        // mandatory and handled by the forced break itself.
        #[cfg(feature = "line-break-dictionaries")]
        let segmenter = *DICTIONARY_LINE_SEGMENTER;
        #[cfg(not(feature = "line-break-dictionaries"))]
        let segmenter = LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default());
        for index in boundary_chars(offsets, segmenter.segment_str(text)) {
            if index > 0 && self.chars[index - 1] != '\n' {
                self.break_before[index] = true;
            }
        }
    }
}

/// Matches ICU's ascending byte offsets to character indices in one pass.
fn boundary_chars(
    offsets: &[usize],
    boundaries: impl Iterator<Item = usize>,
) -> impl Iterator<Item = usize> {
    let mut index = 0;
    boundaries.filter_map(move |boundary| {
        while offsets.get(index).is_some_and(|&offset| offset < boundary) {
            index += 1;
        }
        (offsets.get(index) == Some(&boundary)).then_some(index)
    })
}

/// Default-ignorable characters (joiners, variation selectors, soft hyphen,
/// bidi controls, tags) never decide which font covers a grapheme.
pub(crate) fn is_default_ignorable(c: char) -> bool {
    !c.is_ascii() && CodePointSetData::new::<DefaultIgnorableCodePoint>().contains(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn han_and_kana_gaps_respect_graphemes_and_punctuation() {
        let mut analysis = Analysis::default();
        analysis.analyze("漢か\u{3099}字カ。漢", TextDirection::Auto);
        let offsets = &analysis.offsets;
        assert!(analysis.cjk_gap_before(1, offsets[0]));
        assert!(!analysis.cjk_gap_before(2, offsets[1]));
        assert!(analysis.cjk_gap_before(3, offsets[1]));
        assert!(!analysis.cjk_gap_before(3, offsets[2]));
        assert!(analysis.cjk_gap_before(4, offsets[3]));
        assert!(!analysis.cjk_gap_before(5, offsets[4]));
        assert!(!analysis.cjk_gap_before(6, offsets[5]));
    }
}
