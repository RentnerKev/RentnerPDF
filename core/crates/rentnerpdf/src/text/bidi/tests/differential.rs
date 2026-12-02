//! The levels and paragraphs against unicode-bidi 0.3.18, which the engine
//! used before (a dev-dependency kept for this comparison), with the same
//! ICU character data: generated texts over every bidi class, brackets,
//! explicit controls nested past the depth limit and multi-byte
//! characters, for every paragraph direction.
//!
//! unicode-bidi departs from UAX #9 in two cases, both about bracket pairs
//! in an isolating run sequence that an isolate interrupts (neither is in
//! the conformance files, which both implementations pass): N0 looks for
//! the context before a pair through the sequence's earlier level runs in
//! forward order, and BD16 goes on after a full bracket stack in the next
//! level run. Generated texts with isolate controls therefore have no
//! brackets; `unicode_bidi_departs_from_uax9` shows both cases.

use std::ops::Range;

use proptest::prelude::*;
use unicode_bidi::data_source::{BidiDataSource, BidiMatchedOpeningBracket};
use unicode_bidi::{BidiClass as Reference, BidiInfo, Level};

use super::super::algorithm::Class;
use super::super::{data, resolve_levels};
use crate::text::style::TextDirection;

/// unicode-bidi with the engine's character data.
struct Icu;

impl BidiDataSource for Icu {
    fn bidi_class(&self, c: char) -> Reference {
        match data::class(c) {
            Class::L => Reference::L,
            Class::R => Reference::R,
            Class::AL => Reference::AL,
            Class::EN => Reference::EN,
            Class::ES => Reference::ES,
            Class::ET => Reference::ET,
            Class::AN => Reference::AN,
            Class::CS => Reference::CS,
            Class::NSM => Reference::NSM,
            Class::BN => Reference::BN,
            Class::B => Reference::B,
            Class::S => Reference::S,
            Class::WS => Reference::WS,
            Class::ON => Reference::ON,
            Class::LRE => Reference::LRE,
            Class::LRO => Reference::LRO,
            Class::RLE => Reference::RLE,
            Class::RLO => Reference::RLO,
            Class::PDF => Reference::PDF,
            Class::LRI => Reference::LRI,
            Class::RLI => Reference::RLI,
            Class::FSI => Reference::FSI,
            Class::PDI => Reference::PDI,
        }
    }

    fn bidi_matched_opening_bracket(&self, c: char) -> Option<BidiMatchedOpeningBracket> {
        data::bracket(c).map(|bracket| BidiMatchedOpeningBracket {
            opening: bracket.pair,
            is_open: bracket.opens,
        })
    }
}

type Resolved = (Vec<u8>, Vec<(Range<usize>, u8)>);

fn ours(text: &str, direction: TextDirection) -> Resolved {
    let chars: Vec<char> = text.chars().collect();
    let mut offsets: Vec<usize> = text.char_indices().map(|(offset, _)| offset).collect();
    offsets.push(text.len());
    let mut levels = Vec::new();
    let paragraphs = resolve_levels(&chars, direction, &mut levels)
        .into_iter()
        .map(|(range, level)| (offsets[range.start]..offsets[range.end], level))
        .collect();
    (levels, paragraphs)
}

fn reference(text: &str, direction: TextDirection) -> Resolved {
    let default = match direction {
        TextDirection::Auto => None,
        TextDirection::Ltr => Some(Level::ltr()),
        TextDirection::Rtl => Some(Level::rtl()),
    };
    let info = BidiInfo::new_with_data_source(&Icu, text, default);
    let levels = text
        .char_indices()
        .map(|(offset, _)| info.levels[offset].number())
        .collect();
    let paragraphs = info
        .paragraphs
        .iter()
        .map(|paragraph| (paragraph.range.clone(), paragraph.level.number()))
        .collect();
    (levels, paragraphs)
}

/// Characters of every bidi class, several of them multi-byte.
const POOL: &[char] = &[
    // L
    'a', 'Z', 'ß', '中', '𝐀', // R
    'א', 'ש', '𐤀', // AL
    'ب', 'ۀ', // EN (Extended Arabic-Indic digits are EN)
    '1', '9', '²', '۴', // ES
    '+', '-', // ET
    '#', '$', '%', '°', '€', // AN
    '٣', '\u{600}', // CS
    ',', '.', ':', '/', '\u{A0}', // NSM
    '\u{300}', '\u{591}', '\u{64B}', // BN
    '\u{200D}', '\u{AD}', '\u{FEFF}', '\u{0}', // B
    '\n', '\r', '\u{2029}', '\u{1C}', '\u{85}', // S
    '\t', '\u{1F}', // WS
    ' ', '\u{2003}', '\u{C}',
    // ON and paired brackets, with the canonically equivalent pair
    '!', '"', '&', '*', '@', '(', ')', '[', ']', '{', '}', '\u{2329}', '\u{232A}', '\u{3008}',
    '\u{3009}', '\u{FF08}', '\u{FF09}',
    // LRE, RLE, PDF, LRO, RLO, LRI, RLI, FSI, PDI
    '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}', '\u{2068}',
    '\u{2069}',
];

/// Explicit controls only, for deep nesting.
const CONTROLS: &[char] = &[
    '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}', '\u{2068}',
    '\u{2069}', 'a', 'א', '1', '(', ')',
];

/// Texts unicode-bidi resolves by UAX #9: brackets become `!` (also ON)
/// where isolate controls are present.
fn comparable(text: impl IntoIterator<Item = char>) -> String {
    let text: Vec<char> = text.into_iter().collect();
    let isolates = text.iter().any(|c| ('\u{2066}'..='\u{2069}').contains(c));
    text.into_iter()
        .map(|c| {
            if isolates && data::bracket(c).is_some() {
                '!'
            } else {
                c
            }
        })
        .collect()
}

fn compare(text: &str) -> Result<(), TestCaseError> {
    for direction in [TextDirection::Auto, TextDirection::Ltr, TextDirection::Rtl] {
        prop_assert_eq!(
            ours(text, direction),
            reference(text, direction),
            "{:?} {:?}",
            text,
            direction
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    fn short_texts_match_unicode_bidi(text in prop::collection::vec(prop::sample::select(POOL), 0..24)) {
        compare(&comparable(text))?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn long_texts_match_unicode_bidi(text in prop::collection::vec(prop::sample::select(POOL), 24..400)) {
        compare(&comparable(text))?;
    }

    /// Embeddings and isolates beyond depth 125, and bracket stacks past 63.
    #[test]
    fn deep_nesting_matches_unicode_bidi(
        depth in 100usize..200,
        opener in prop::sample::select(vec!['\u{202A}', '\u{202B}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}', '\u{2068}', '(']),
        tail in prop::collection::vec(prop::sample::select(CONTROLS), 0..300),
    ) {
        compare(&comparable(std::iter::repeat_n(opener, depth).chain(tail)))?;
    }
}

#[test]
fn bracket_data_matches_unicode_bidi() {
    // unicode-bidi's own bracket table (Unicode 16), through the trait's
    // default method.
    struct Builtin;
    impl BidiDataSource for Builtin {
        fn bidi_class(&self, _: char) -> Reference {
            Reference::ON
        }
    }
    let mut differ = Vec::new();
    for c in (0..=0x10_FFFF).filter_map(char::from_u32) {
        let builtin = Builtin
            .bidi_matched_opening_bracket(c)
            .map(|bracket| (bracket.opening, bracket.is_open));
        let ours = data::bracket(c).map(|bracket| (bracket.pair, bracket.opens));
        if ours != builtin {
            differ.push(format!("U+{:04X} {ours:?} {builtin:?}", u32::from(c)));
        }
    }
    // The one pair newer than unicode-bidi's table (Unicode 16).
    assert_eq!(
        differ,
        [
            "U+2E62 Some(('\\u{2e62}', true)) None",
            "U+2E63 Some(('\\u{2e62}', false)) None",
        ]
    );
}

#[test]
fn unicode_bidi_departs_from_uax9() {
    // N0: the pair encloses only L, opposite to the paragraph's R. The
    // context before it is א (R), after the isolate, so the pair takes R
    // (level 1); unicode-bidi finds `a`, the first character of the
    // sequence, and gives the pair L (level 2).
    let text = "a\u{5D0}\u{2066}a\u{2069}{a}";
    assert_eq!(ours(text, TextDirection::Rtl).0, [2, 1, 1, 2, 1, 1, 2, 1]);
    assert_eq!(
        reference(text, TextDirection::Rtl).0,
        [2, 1, 1, 2, 1, 2, 2, 2]
    );

    // BD16: the 64th opening bracket stops pairing for the whole sequence,
    // so the closing bracket is a plain neutral between two R (level 1);
    // unicode-bidi pairs it after the isolate (level 0).
    let text: String = std::iter::repeat_n('(', 64)
        .chain("\u{2066}a\u{2069}\u{5D0})\u{5D0}".chars())
        .collect();
    assert_eq!(ours(&text, TextDirection::Ltr).0[68], 1);
    assert_eq!(reference(&text, TextDirection::Ltr).0[68], 0);
}
