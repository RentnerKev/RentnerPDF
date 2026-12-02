//! The character data of the bidi algorithm from ICU4X's compiled
//! Unicode properties: `Bidi_Class`, and for paired brackets
//! `Bidi_Paired_Bracket_Type` with `Bidi_Mirroring_Glyph`, which is the
//! paired bracket for every bracket (BidiBrackets.txt).

use icu_properties::CodePointMapData;
use icu_properties::props::{BidiClass, BidiMirroringGlyph, BidiPairedBracketType};

use super::algorithm::{Bracket, Class};

/// The `Bidi_Class` of a character.
pub(crate) fn class(c: char) -> Class {
    match CodePointMapData::<BidiClass>::new().get(c) {
        BidiClass::LeftToRight => Class::L,
        BidiClass::RightToLeft => Class::R,
        BidiClass::ArabicLetter => Class::AL,
        BidiClass::EuropeanNumber => Class::EN,
        BidiClass::EuropeanSeparator => Class::ES,
        BidiClass::EuropeanTerminator => Class::ET,
        BidiClass::ArabicNumber => Class::AN,
        BidiClass::CommonSeparator => Class::CS,
        BidiClass::NonspacingMark => Class::NSM,
        BidiClass::BoundaryNeutral => Class::BN,
        BidiClass::ParagraphSeparator => Class::B,
        BidiClass::SegmentSeparator => Class::S,
        BidiClass::WhiteSpace => Class::WS,
        BidiClass::LeftToRightEmbedding => Class::LRE,
        BidiClass::LeftToRightOverride => Class::LRO,
        BidiClass::RightToLeftEmbedding => Class::RLE,
        BidiClass::RightToLeftOverride => Class::RLO,
        BidiClass::PopDirectionalFormat => Class::PDF,
        BidiClass::LeftToRightIsolate => Class::LRI,
        BidiClass::RightToLeftIsolate => Class::RLI,
        BidiClass::FirstStrongIsolate => Class::FSI,
        BidiClass::PopDirectionalIsolate => Class::PDI,
        // OtherNeutral, and any class a later Unicode version adds.
        _ => Class::ON,
    }
}

/// The paired bracket a character is, if any. Brackets with a canonical
/// decomposition (U+2329, U+232A) pair like their decompositions
/// (U+3008, U+3009), as BD16 requires; they are the only ones.
pub(crate) fn bracket(c: char) -> Option<Bracket> {
    let data = CodePointMapData::<BidiMirroringGlyph>::new().get(c);
    let (opening, opens) = match data.paired_bracket_type {
        BidiPairedBracketType::Open => (c, true),
        BidiPairedBracketType::Close => (data.mirroring_glyph?, false),
        _ => return None,
    };
    let pair = match opening {
        '\u{2329}' => '\u{3008}',
        other => other,
    };
    Some(Bracket { pair, opens })
}
