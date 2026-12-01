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

use icu_properties::props::{BidiClass, DefaultIgnorableCodePoint, Script};
use icu_properties::{CodePointMapData, CodePointSetData, PropertyNamesShortBorrowed};
use icu_segmenter::options::LineBreakOptions;
use icu_segmenter::{GraphemeClusterSegmenter, LineSegmenter};
use unicode_bidi::{BidiInfo, Level};

use super::style::TextDirection;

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
        self.analyze_bidi(text, direction);
        self.analyze_scripts();
        self.analyze_boundaries(text);
    }

    /// Index of the character starting at byte `offset`, if any.
    pub(crate) fn char_at(&self, offset: usize) -> Option<usize> {
        self.offsets[..self.chars.len()].binary_search(&offset).ok()
    }

    fn analyze_bidi(&mut self, text: &str, direction: TextDirection) {
        let default_level = match direction {
            TextDirection::Auto => None,
            TextDirection::Ltr => Some(Level::ltr()),
            TextDirection::Rtl => Some(Level::rtl()),
        };
        let bidi = BidiInfo::new_with_data_source(
            &CodePointMapData::<BidiClass>::new(),
            text,
            default_level,
        );
        self.levels.clear();
        self.levels.extend(
            self.offsets[..self.chars.len()]
                .iter()
                .map(|&offset| bidi.levels.get(offset).map_or(0, Level::number)),
        );
        self.paragraphs.clear();
        self.paragraphs
            .extend(bidi.paragraphs.iter().map(|paragraph| BidiParagraph {
                text: paragraph.range.clone(),
                level: paragraph.level.number(),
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
        self.grapheme_start.clear();
        self.grapheme_start.resize(count, false);
        for boundary in GraphemeClusterSegmenter::new().segment_str(text) {
            if let Some(index) = self.char_at(boundary) {
                self.grapheme_start[index] = true;
            }
        }
        self.break_before.clear();
        self.break_before.resize(count, false);
        // Only soft wrap opportunities: the boundary after a forced break is
        // mandatory and handled by the forced break itself.
        #[cfg(feature = "line-break-dictionaries")]
        let segmenter = LineSegmenter::new_dictionary(LineBreakOptions::default());
        #[cfg(not(feature = "line-break-dictionaries"))]
        let segmenter = LineSegmenter::new_for_non_complex_scripts(LineBreakOptions::default());
        for boundary in segmenter.segment_str(text) {
            if let Some(index) = self.char_at(boundary)
                && index > 0
                && self.chars[index - 1] != '\n'
            {
                self.break_before[index] = true;
            }
        }
    }
}

/// Default-ignorable characters (joiners, variation selectors, soft hyphen,
/// bidi controls, tags) never decide which font covers a grapheme.
pub(crate) fn is_default_ignorable(c: char) -> bool {
    CodePointSetData::new::<DefaultIgnorableCodePoint>().contains(c)
}
