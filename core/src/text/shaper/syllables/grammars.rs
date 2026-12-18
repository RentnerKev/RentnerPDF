//! The categories of characters and the grammars of HarfRust's Indic, Khmer
//! and Myanmar shapers.
//!
//! The categories are those of HarfRust 0.16.2, which HarfBuzz derives from
//! the Indic syllabic and positional categories of Unicode 18.0.0 with
//! changes of its own, and the grammars are its rules, here as patterns.

use super::{ANY, Grammar, Pattern, one};

/// No category: the character takes part in no syllable.
pub(super) const X: u8 = 0;
/// A consonant.
const C: u8 = 1;
/// An independent vowel.
const V: u8 = 2;
/// A nukta, or a dot below in Myanmar.
const N: u8 = 3;
/// A virama, or a coeng in Khmer.
const H: u8 = 4;
const ZWNJ: u8 = 5;
const ZWJ: u8 = 6;
/// A dependent vowel.
const M: u8 = 7;
/// A syllable modifier, such as a bindu or a visarga.
const SM: u8 = 8;
/// A cantillation mark or a Myanmar vowel sign that goes with the tones.
const A: u8 = 9;
/// A character that stands for a consonant, such as a digit.
const GB: u8 = 10;
/// The dotted circle.
const DC: u8 = 11;
/// A register shifter.
const RS: u8 = 12;
/// A dependent vowel after the base, which a syllable modifier can precede.
const MPST: u8 = 13;
/// A repha, written before the base but encoded as a character of its own.
const REPHA: u8 = 14;
/// A ra, which can become a repha.
const RA: u8 = 15;
/// A medial consonant.
const CM: u8 = 16;
/// A symbol that takes marks, such as an avagraha.
const SYMBOL: u8 = 17;
/// A consonant with a stacker.
const CS: u8 = 18;
/// Dependent vowels of Khmer and Myanmar, by where they go.
const VABV: u8 = 20;
const VBLW: u8 = 21;
const VPRE: u8 = 22;
const VPST: u8 = 23;
/// Khmer register shifters and the robat.
const ROBATIC: u8 = 25;
/// Khmer signs that go above.
const XGROUP: u8 = 26;
/// Khmer signs that go after.
const YGROUP: u8 = 27;
/// The Myanmar asat.
const AS: u8 = 32;
/// Myanmar medials ha, ra, wa and ya.
const MH: u8 = 35;
const MR: u8 = 36;
const MW: u8 = 37;
const MY: u8 = 38;
/// Myanmar pwo and other tone marks.
const PT: u8 = 39;
/// A variation selector.
const VS: u8 = 40;
/// The Mon medial la.
const ML: u8 = 41;
/// A syllable modifier after the base, such as a superscript digit.
const SMPST: u8 = 57;

/// The category of `character`.
pub(super) fn category(character: char) -> u8 {
    let code = u32::from(character);
    let at = CATEGORIES.partition_point(|&(_, last, _)| last < code);
    match CATEGORIES.get(at) {
        Some(&(first, _, category)) if first <= code => category,
        _ => X,
    }
}

/// Where the dotted circle goes in the broken syllable `range`: after the
/// repha that starts it. HarfRust looks for a repha only in the Indic and
/// Khmer shapers, and for one written as ra and virama only in the Indic one.
pub(super) fn circle(grammar: Grammar, categories: &[u8], range: std::ops::Range<usize>) -> usize {
    let mut at = range.start;
    if grammar == Grammar::Myanmar {
        return at;
    }
    while at < range.end && categories.get(at) == Some(&REPHA) {
        at += 1;
    }
    if grammar == Grammar::Indic
        && at + 1 < range.end
        && categories.get(at..at + 2) == Some(&[RA, H])
    {
        at += 2;
    }
    at
}

pub(super) mod indic {
    use super::super::Pattern::{All, Any, Many, Maybe};
    use super::*;

    const CONSONANT: Pattern = one(&[C, RA]);
    const NUKTA: Pattern = one(&[N]);
    const JOINER: Pattern = one(&[ZWJ, ZWNJ]);
    const MODIFIER: Pattern = All(&[
        Maybe(&All(&[Maybe(&one(&[ZWNJ])), one(&[RS])])),
        Maybe(&All(&[NUKTA, Maybe(&NUKTA)])),
    ]);
    const REPH: Pattern = Any(&[All(&[one(&[RA]), one(&[H])]), one(&[REPHA])]);
    const SYLLABLE_MODIFIER: Pattern = one(&[SM, SMPST]);
    const CN: Pattern = All(&[CONSONANT, Maybe(&one(&[ZWJ])), MODIFIER]);
    const MATRA_GROUP: Pattern = All(&[
        Many(&JOINER),
        Any(&[
            one(&[M]),
            All(&[Maybe(&SYLLABLE_MODIFIER), one(&[MPST])]),
        ]),
        Maybe(&NUKTA),
        Maybe(&one(&[H])),
    ]);
    const SYLLABLE_TAIL: Pattern = All(&[
        Maybe(&All(&[
            Maybe(&JOINER),
            SYLLABLE_MODIFIER,
            Maybe(&SYLLABLE_MODIFIER),
            Maybe(&one(&[ZWNJ])),
        ])),
        Many(&one(&[A])),
    ]);
    const HALANT_GROUP: Pattern = All(&[
        Maybe(&JOINER),
        one(&[H]),
        Maybe(&All(&[one(&[ZWJ]), Maybe(&NUKTA)])),
    ]);
    const FINAL_HALANT_GROUP: Pattern =
        Any(&[HALANT_GROUP, All(&[one(&[H]), one(&[ZWNJ])])]);
    const COMPLEX_SYLLABLE_TAIL: Pattern = All(&[
        Many(&All(&[HALANT_GROUP, CN])),
        Maybe(&one(&[CM])),
        Any(&[FINAL_HALANT_GROUP, Many(&MATRA_GROUP)]),
        SYLLABLE_TAIL,
    ]);

    /// The rule of broken syllables in [`RULES`].
    pub(in super::super) const BROKEN: u8 = 5;

    /// Consonant syllables, vowel syllables, standalone clusters, symbol
    /// clusters, a syllable modifier on its own, broken syllables and others.
    pub(in super::super) const RULES: &[Pattern] = &[
        All(&[Maybe(&one(&[REPHA, CS])), CN, COMPLEX_SYLLABLE_TAIL]),
        All(&[
            Maybe(&REPH),
            one(&[V]),
            MODIFIER,
            Any(&[one(&[ZWJ]), COMPLEX_SYLLABLE_TAIL]),
        ]),
        All(&[
            Any(&[
                All(&[Maybe(&one(&[REPHA, CS])), one(&[GB])]),
                All(&[Maybe(&REPH), one(&[DC])]),
            ]),
            MODIFIER,
            COMPLEX_SYLLABLE_TAIL,
        ]),
        All(&[one(&[SYMBOL]), Maybe(&NUKTA), SYLLABLE_TAIL]),
        one(&[SMPST]),
        All(&[Maybe(&REPH), MODIFIER, COMPLEX_SYLLABLE_TAIL]),
        ANY,
    ];
}

pub(super) mod khmer {
    use super::super::Pattern::{All, Any, Many, Maybe};
    use super::*;

    const CONSONANT: Pattern = one(&[C, RA, V]);
    const JOINER: Pattern = one(&[ZWJ, ZWNJ]);
    const CN: Pattern = All(&[
        CONSONANT,
        Maybe(&All(&[Maybe(&JOINER), one(&[ROBATIC])])),
    ]);
    const XGROUP_: Pattern = Many(&All(&[Many(&JOINER), one(&[XGROUP])]));
    const MATRA_GROUP: Pattern = All(&[
        Maybe(&one(&[VPRE])),
        XGROUP_,
        Maybe(&one(&[VBLW])),
        XGROUP_,
        Maybe(&All(&[Maybe(&JOINER), one(&[VABV])])),
        XGROUP_,
        Maybe(&one(&[VPST])),
    ]);
    const SYLLABLE_TAIL: Pattern = All(&[
        XGROUP_,
        MATRA_GROUP,
        XGROUP_,
        Maybe(&All(&[one(&[H]), CONSONANT])),
        Many(&one(&[YGROUP])),
    ]);
    const BROKEN_CLUSTER: Pattern = All(&[
        Maybe(&one(&[ROBATIC])),
        Many(&All(&[one(&[H]), CN])),
        Any(&[one(&[H]), SYLLABLE_TAIL]),
    ]);

    /// The rule of broken syllables in [`RULES`].
    pub(in super::super) const BROKEN: u8 = 1;

    /// Consonant syllables, broken syllables and others.
    pub(in super::super) const RULES: &[Pattern] = &[
        All(&[Any(&[CN, one(&[GB, DC])]), BROKEN_CLUSTER]),
        BROKEN_CLUSTER,
        ANY,
    ];
}

pub(super) mod myanmar {
    use super::super::Pattern::{All, Any, Many, Maybe};
    use super::*;

    const KINZI: Pattern = All(&[one(&[RA]), one(&[AS]), one(&[H])]);
    const DOT_BELOW: Pattern = Maybe(&All(&[one(&[N]), Maybe(&one(&[AS]))]));
    const MEDIAL_GROUP: Pattern = All(&[
        Maybe(&one(&[MY])),
        Maybe(&one(&[AS])),
        Maybe(&one(&[MR])),
        Maybe(&All(&[
            Any(&[
                All(&[one(&[MW]), Maybe(&one(&[MH])), Maybe(&one(&[ML]))]),
                All(&[one(&[MH]), Maybe(&one(&[ML]))]),
                one(&[ML]),
            ]),
            Maybe(&one(&[AS])),
        ])),
    ]);
    const MAIN_VOWEL_GROUP: Pattern = All(&[
        Many(&All(&[one(&[VPRE]), Maybe(&one(&[VS]))])),
        Many(&one(&[VABV])),
        Many(&one(&[VBLW])),
        Many(&one(&[A])),
        DOT_BELOW,
    ]);
    const POST_VOWEL_GROUP: Pattern = All(&[
        one(&[VPST]),
        Maybe(&one(&[MH])),
        Maybe(&one(&[ML])),
        Many(&one(&[AS])),
        Many(&one(&[VABV])),
        Many(&one(&[A])),
        DOT_BELOW,
    ]);
    const TONE_GROUP: Pattern = Any(&[
        one(&[SM, SMPST]),
        All(&[
            one(&[PT]),
            Many(&one(&[A])),
            Maybe(&one(&[N])),
            Maybe(&one(&[AS])),
        ]),
    ]);
    const COMPLEX_SYLLABLE_TAIL: Pattern = All(&[
        Many(&one(&[AS])),
        MEDIAL_GROUP,
        MAIN_VOWEL_GROUP,
        Many(&POST_VOWEL_GROUP),
        Many(&TONE_GROUP),
        Maybe(&one(&[ZWJ, ZWNJ])),
    ]);
    const SYLLABLE_TAIL: Pattern = All(&[
        Many(&All(&[one(&[H]), one(&[C, RA, V]), Maybe(&one(&[VS]))])),
        Any(&[one(&[H]), COMPLEX_SYLLABLE_TAIL]),
    ]);

    /// The rule of broken syllables in [`RULES`].
    pub(in super::super) const BROKEN: u8 = 2;

    /// Consonant syllables, a joiner or syllable modifier on its own, broken
    /// syllables and others. An independent vowel is a consonant here.
    pub(in super::super) const RULES: &[Pattern] = &[
        All(&[
            Maybe(&Any(&[KINZI, one(&[CS])])),
            one(&[C, RA, V, GB, DC]),
            Maybe(&one(&[VS])),
            SYLLABLE_TAIL,
        ]),
        one(&[ZWJ, ZWNJ, SMPST]),
        All(&[Maybe(&KINZI), Maybe(&one(&[VS])), SYLLABLE_TAIL]),
        ANY,
    ];
}

/// The categories of the characters that have one, as ranges.
#[rustfmt::skip]
const CATEGORIES: &[(u32, u32, u8)] = &[
    (0x002D, 0x002D, GB), (0x0030, 0x0039, GB), (0x00A0, 0x00A0, GB), (0x00B2, 0x00B3, SMPST),
    (0x00D7, 0x00D7, GB), (0x0900, 0x0903, SM), (0x0904, 0x0914, V), (0x0915, 0x092F, C),
    (0x0930, 0x0930, RA), (0x0931, 0x0939, C), (0x093A, 0x093B, M), (0x093C, 0x093C, N),
    (0x093D, 0x093D, SYMBOL), (0x093E, 0x094C, M), (0x094D, 0x094D, H), (0x094E, 0x094F, M),
    (0x0951, 0x0952, A), (0x0953, 0x0954, SM), (0x0955, 0x0957, M), (0x0958, 0x095F, C),
    (0x0960, 0x0961, V), (0x0962, 0x0963, M), (0x0966, 0x096F, GB), (0x0972, 0x0977, V),
    (0x0978, 0x097F, C), (0x0980, 0x0980, GB), (0x0981, 0x0983, SM), (0x0985, 0x098C, V),
    (0x098F, 0x0990, V), (0x0993, 0x0994, V), (0x0995, 0x09A8, C), (0x09AA, 0x09AF, C),
    (0x09B0, 0x09B0, RA), (0x09B2, 0x09B2, C), (0x09B6, 0x09B9, C), (0x09BC, 0x09BC, N),
    (0x09BD, 0x09BD, SYMBOL), (0x09BE, 0x09C4, M), (0x09C7, 0x09C8, M), (0x09CB, 0x09CC, M),
    (0x09CD, 0x09CD, H), (0x09CE, 0x09CE, C), (0x09D7, 0x09D7, M), (0x09DC, 0x09DD, C),
    (0x09DF, 0x09DF, C), (0x09E0, 0x09E1, V), (0x09E2, 0x09E3, M), (0x09E6, 0x09EF, GB),
    (0x09F0, 0x09F0, RA), (0x09F1, 0x09F1, C), (0x09FC, 0x09FC, GB), (0x09FE, 0x09FE, SM),
    (0x0A01, 0x0A03, SM), (0x0A05, 0x0A0A, V), (0x0A0F, 0x0A10, V), (0x0A13, 0x0A14, V),
    (0x0A15, 0x0A28, C), (0x0A2A, 0x0A2F, C), (0x0A30, 0x0A30, RA), (0x0A32, 0x0A33, C),
    (0x0A35, 0x0A36, C), (0x0A38, 0x0A39, C), (0x0A3C, 0x0A3C, N), (0x0A3E, 0x0A3F, M),
    (0x0A40, 0x0A40, MPST), (0x0A41, 0x0A42, M), (0x0A47, 0x0A48, M), (0x0A4B, 0x0A4C, M),
    (0x0A4D, 0x0A4D, H), (0x0A51, 0x0A51, M), (0x0A59, 0x0A5C, C), (0x0A5E, 0x0A5E, C),
    (0x0A66, 0x0A6F, GB), (0x0A70, 0x0A71, SM), (0x0A72, 0x0A73, C), (0x0A75, 0x0A75, CM),
    (0x0A81, 0x0A83, SM), (0x0A85, 0x0A8D, V), (0x0A8F, 0x0A91, V), (0x0A93, 0x0A94, V),
    (0x0A95, 0x0AA8, C), (0x0AAA, 0x0AAF, C), (0x0AB0, 0x0AB0, RA), (0x0AB2, 0x0AB3, C),
    (0x0AB5, 0x0AB9, C), (0x0ABC, 0x0ABC, N), (0x0ABD, 0x0ABD, SYMBOL), (0x0ABE, 0x0AC5, M),
    (0x0AC7, 0x0AC9, M), (0x0ACB, 0x0ACC, M), (0x0ACD, 0x0ACD, H), (0x0AE0, 0x0AE1, V),
    (0x0AE2, 0x0AE3, M), (0x0AE6, 0x0AEF, GB), (0x0AF9, 0x0AF9, C), (0x0AFA, 0x0AFA, A),
    (0x0AFB, 0x0AFB, N), (0x0AFC, 0x0AFC, A), (0x0AFD, 0x0AFF, N), (0x0B01, 0x0B03, SM),
    (0x0B05, 0x0B0C, V), (0x0B0F, 0x0B10, V), (0x0B13, 0x0B14, V), (0x0B15, 0x0B28, C),
    (0x0B2A, 0x0B2F, C), (0x0B30, 0x0B30, RA), (0x0B32, 0x0B33, C), (0x0B35, 0x0B39, C),
    (0x0B3C, 0x0B3C, N), (0x0B3D, 0x0B3D, SYMBOL), (0x0B3E, 0x0B44, M), (0x0B47, 0x0B48, M),
    (0x0B4B, 0x0B4C, M), (0x0B4D, 0x0B4D, H), (0x0B53, 0x0B54, M), (0x0B55, 0x0B55, N),
    (0x0B56, 0x0B57, M), (0x0B5C, 0x0B5D, C), (0x0B5F, 0x0B5F, C), (0x0B60, 0x0B61, V),
    (0x0B62, 0x0B63, M), (0x0B66, 0x0B6F, GB), (0x0B71, 0x0B71, C), (0x0B82, 0x0B82, SM),
    (0x0B85, 0x0B8A, V), (0x0B8E, 0x0B90, V), (0x0B92, 0x0B94, V), (0x0B95, 0x0B95, C),
    (0x0B99, 0x0B9A, C), (0x0B9C, 0x0B9C, C), (0x0B9E, 0x0B9F, C), (0x0BA3, 0x0BA4, C),
    (0x0BA8, 0x0BAA, C), (0x0BAE, 0x0BAF, C), (0x0BB0, 0x0BB0, RA), (0x0BB1, 0x0BB9, C),
    (0x0BBE, 0x0BC2, M), (0x0BC6, 0x0BC8, M), (0x0BCA, 0x0BCC, M), (0x0BCD, 0x0BCD, H),
    (0x0BD7, 0x0BD7, M), (0x0BE6, 0x0BEF, GB), (0x0C00, 0x0C04, SM), (0x0C05, 0x0C0C, V),
    (0x0C0E, 0x0C10, V), (0x0C12, 0x0C14, V), (0x0C15, 0x0C28, C), (0x0C2A, 0x0C2F, C),
    (0x0C30, 0x0C30, RA), (0x0C31, 0x0C39, C), (0x0C3C, 0x0C3C, N), (0x0C3D, 0x0C3D, SYMBOL),
    (0x0C3E, 0x0C44, M), (0x0C46, 0x0C48, M), (0x0C4A, 0x0C4C, M), (0x0C4D, 0x0C4D, H),
    (0x0C55, 0x0C56, M), (0x0C58, 0x0C5A, C), (0x0C5D, 0x0C5D, C), (0x0C60, 0x0C61, V),
    (0x0C62, 0x0C63, M), (0x0C66, 0x0C6F, GB), (0x0C80, 0x0C80, GB), (0x0C81, 0x0C83, SM),
    (0x0C85, 0x0C8C, V), (0x0C8E, 0x0C90, V), (0x0C92, 0x0C94, V), (0x0C95, 0x0CA8, C),
    (0x0CAA, 0x0CAF, C), (0x0CB0, 0x0CB0, RA), (0x0CB1, 0x0CB3, C), (0x0CB5, 0x0CB9, C),
    (0x0CBC, 0x0CBC, N), (0x0CBD, 0x0CBD, SYMBOL), (0x0CBE, 0x0CC4, M), (0x0CC6, 0x0CC8, M),
    (0x0CCA, 0x0CCC, M), (0x0CCD, 0x0CCD, H), (0x0CD5, 0x0CD6, M), (0x0CDD, 0x0CDE, C),
    (0x0CE0, 0x0CE1, V), (0x0CE2, 0x0CE3, M), (0x0CE6, 0x0CEF, GB), (0x0CF1, 0x0CF2, CS),
    (0x0CF3, 0x0CF3, SM), (0x0D00, 0x0D03, SM), (0x0D04, 0x0D04, GB), (0x0D05, 0x0D0C, V),
    (0x0D0E, 0x0D10, V), (0x0D12, 0x0D14, V), (0x0D15, 0x0D2F, C), (0x0D30, 0x0D30, RA),
    (0x0D31, 0x0D3A, C), (0x0D3B, 0x0D3C, M), (0x0D3D, 0x0D3D, SYMBOL), (0x0D3E, 0x0D44, M),
    (0x0D46, 0x0D48, M), (0x0D4A, 0x0D4C, M), (0x0D4D, 0x0D4D, H), (0x0D4E, 0x0D4E, REPHA),
    (0x0D54, 0x0D56, C), (0x0D57, 0x0D57, M), (0x0D5F, 0x0D61, V), (0x0D62, 0x0D63, M),
    (0x0D66, 0x0D6F, GB), (0x0D7A, 0x0D7F, C), (0x1000, 0x1003, C), (0x1004, 0x1004, RA),
    (0x1005, 0x101A, C), (0x101B, 0x101B, RA), (0x101C, 0x1020, C), (0x1021, 0x102A, V),
    (0x102B, 0x102C, VPST), (0x102D, 0x102E, VABV), (0x102F, 0x1030, VBLW), (0x1031, 0x1031, VPRE),
    (0x1032, 0x1032, A), (0x1033, 0x1035, VABV), (0x1036, 0x1036, A), (0x1037, 0x1037, N),
    (0x1038, 0x1038, SM), (0x1039, 0x1039, H), (0x103A, 0x103A, AS), (0x103B, 0x103B, MY),
    (0x103C, 0x103C, MR), (0x103D, 0x103D, MW), (0x103E, 0x103E, MH), (0x103F, 0x103F, C),
    (0x1040, 0x104B, GB), (0x104E, 0x104E, C), (0x1050, 0x1051, C), (0x1052, 0x1055, V),
    (0x1056, 0x1057, VPST), (0x1058, 0x1059, VBLW), (0x105A, 0x105A, RA), (0x105B, 0x105D, C),
    (0x105E, 0x105F, MY), (0x1060, 0x1060, ML), (0x1061, 0x1061, C), (0x1062, 0x1062, VPST),
    (0x1063, 0x1064, PT), (0x1065, 0x1066, C), (0x1067, 0x1068, VPST), (0x1069, 0x106D, PT),
    (0x106E, 0x1070, C), (0x1071, 0x1074, VABV), (0x1075, 0x1081, C), (0x1082, 0x1082, MW),
    (0x1083, 0x1083, VPST), (0x1084, 0x1084, VPRE), (0x1085, 0x1086, VABV), (0x1087, 0x108D, SM),
    (0x108E, 0x108E, C), (0x108F, 0x108F, SM), (0x1090, 0x1099, GB), (0x109A, 0x109C, SM),
    (0x109D, 0x109D, VABV), (0x1780, 0x1799, C), (0x179A, 0x179A, RA), (0x179B, 0x17A2, C),
    (0x17A3, 0x17B3, V), (0x17B6, 0x17B6, VPST), (0x17B7, 0x17BA, VABV), (0x17BB, 0x17BD, VBLW),
    (0x17BE, 0x17BE, VABV), (0x17BF, 0x17C0, VPST), (0x17C1, 0x17C3, VPRE), (0x17C4, 0x17C5, VPST),
    (0x17C6, 0x17C6, XGROUP), (0x17C7, 0x17C8, YGROUP), (0x17C9, 0x17CA, ROBATIC),
    (0x17CB, 0x17CB, XGROUP), (0x17CC, 0x17CC, ROBATIC), (0x17CD, 0x17D1, XGROUP),
    (0x17D2, 0x17D2, H), (0x17D3, 0x17D3, YGROUP), (0x17D9, 0x17D9, GB), (0x17DC, 0x17DC, SYMBOL),
    (0x17DD, 0x17DD, YGROUP), (0x17E0, 0x17E9, GB), (0x1CD0, 0x1CD2, A), (0x1CD4, 0x1CE8, A),
    (0x1CE9, 0x1CEC, SYMBOL), (0x1CED, 0x1CED, A), (0x1CEE, 0x1CF1, SYMBOL), (0x1CF2, 0x1CF3, C),
    (0x1CF4, 0x1CF4, A), (0x1CF5, 0x1CF6, CS), (0x1CF7, 0x1CF9, A), (0x1CFA, 0x1CFA, GB),
    (0x200C, 0x200C, ZWNJ), (0x200D, 0x200D, ZWJ), (0x2010, 0x2015, GB), (0x2022, 0x2022, GB),
    (0x2074, 0x2074, SMPST), (0x2082, 0x2084, SMPST), (0x25CC, 0x25CC, DC), (0x25FB, 0x25FE, GB),
    (0xA8E0, 0xA8F1, A), (0xA8F2, 0xA8F7, SYMBOL), (0xA8FE, 0xA8FE, V), (0xA8FF, 0xA8FF, M),
    (0xA9E0, 0xA9E4, C), (0xA9E5, 0xA9E5, VABV), (0xA9E7, 0xA9EF, C), (0xA9F0, 0xA9F9, GB),
    (0xA9FA, 0xA9FE, C), (0xAA60, 0xAA6F, C), (0xAA71, 0xAA73, C), (0xAA74, 0xAA76, GB),
    (0xAA7A, 0xAA7A, C), (0xAA7B, 0xAA7B, PT), (0xAA7C, 0xAA7D, N), (0xAA7E, 0xAA7F, C),
    (0xFE00, 0xFE0F, VS), (0x11301, 0x11303, SM), (0x1133B, 0x1133C, N), (0x116D0, 0x116E3, GB),
    (0x11B0A, 0x11B0A, C), (0x11DF0, 0x11DF0, SM), (0x11DF1, 0x11DF1, C),
];
