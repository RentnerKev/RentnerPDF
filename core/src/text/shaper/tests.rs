#![allow(
    clippy::expect_used,
    reason = "licensed reference fonts and shaping fixtures are valid"
)]

use super::features::Plan;
use super::*;

#[path = "script_cases.rs"]
mod script_cases;
use crate::fonts::sfnt::Location;
use crate::text::fonts::{FontOrigin, FontRegistry, Variation};
use crate::text::run_cache::RawGlyph;
use crate::text::style::NumericVariants;
use harfrust::{Buffer, Feature, ShapeOptions, ShapePlan, ShaperFont, Tag};

struct Case {
    bytes: &'static [u8],
    script: [u8; 4],
    language: &'static str,
    rtl: bool,
    vertical: bool,
    text: &'static [&'static str],
}

const LATIN: &[u8] = include_bytes!("../../../../web/src/fonts/NotoSans-Regular.ttf");
const VARIABLE: &[u8] = include_bytes!("../../../../fixtures/fonts/OpenSans-Variable-Subset.ttf");
const ARABIC: &[u8] = include_bytes!("../../../../fixtures/fonts/NotoNaskhArabic-Regular.ttf");
const HEBREW: &[u8] = include_bytes!("../../../../fixtures/fonts/NotoSansHebrew-Regular.ttf");
const DEVANAGARI: &[u8] =
    include_bytes!("../../../../fixtures/fonts/NotoSansDevanagari-Subset.ttf");
const THAI: &[u8] = include_bytes!("../../../../fixtures/fonts/NotoSansThai-Regular.ttf");
const CJK: &[u8] = include_bytes!("../../../../fixtures/fonts/NotoSansCJKjp-Subset.otf");
const EMOJI: &[u8] = include_bytes!("../../../../fixtures/fonts/NotoColorEmoji-COLRv1-Subset.ttf");
const CORPUS: &[Case] = &[
    Case {
        bytes: LATIN,
        script: *b"Latn",
        language: "de",
        rtl: false,
        vertical: false,
        text: &[
            "office affinity",
            "AV To Wa",
            "Gërt",
            "Lȩ́",
            "Auftrag 12345",
            "a\u{00AD}b",
            "a\u{200C}\u{0301}",
        ],
    },
    Case {
        bytes: VARIABLE,
        script: *b"Latn",
        language: "en",
        rtl: false,
        vertical: false,
        text: &["AV Wa Try", "office", "Straße", "Français"],
    },
    Case {
        bytes: ARABIC,
        script: *b"Arab",
        language: "ar",
        rtl: true,
        vertical: false,
        text: &[
            "مرحبا بالعالم",
            "السَّلَامُ عَلَيْكُمْ",
            "ب\u{200C}ب",
            "ب\u{200C}\u{064E}ب",
            "ب\u{200D}ب",
            "لا",
            "فاتورة",
        ],
    },
    Case {
        bytes: HEBREW,
        script: *b"Hebr",
        language: "he",
        rtl: true,
        vertical: false,
        text: &["שָׁלוֹם", "חשבונית", "מִסְמָךְ"],
    },
    Case {
        bytes: DEVANAGARI,
        script: *b"Deva",
        language: "hi",
        rtl: false,
        vertical: false,
        text: &["नमस्ते", "दस्तावेज़", "किं", "क्षि", "प्रतिक्रिया", "श्री", "आर्क"],
    },
    Case {
        bytes: THAI,
        script: *b"Thai",
        language: "th",
        rtl: false,
        vertical: false,
        text: &["ภาษาไทย", "น้ำ", "เก้า", "ก\u{0E3A}\u{0E38}"],
    },
    Case {
        bytes: CJK,
        script: *b"Hani",
        language: "ja",
        rtl: false,
        vertical: true,
        text: &["日本語", "你好", "字。、（）"],
    },
    Case {
        bytes: EMOJI,
        script: *b"Zyyy",
        language: "en",
        rtl: false,
        vertical: false,
        text: &["😀", "👩‍💻", "❤️"],
    },
];

#[test]
fn glyphs_clusters_and_positions_match_reference() {
    compare(CORPUS);
}

#[test]
fn repeated_glyphs_keep_their_context_in_a_warm_plan() {
    let mut registry = FontRegistry::default();
    let id = registry
        .register(LATIN.to_vec(), FontOrigin::User)
        .expect("Latin font");
    let face = registry.face(id).expect("registered face");
    let tables = face.shaping_tables().expect("shaping tables");
    let font = face.reference_font().expect("reference font");
    let variation = Variation::default();
    let location = Location::default();
    let mut key = RunKey {
        font: id,
        variation: &variation,
        rtl: false,
        vertical: false,
        script: *b"Latn",
        language: None,
        ligatures: true,
        numeric: NumericVariants::default(),
        text: "",
        pre: "",
        post: "",
    };
    let plan = Plan::new(&tables, &location, &key);
    assert!(plan.gpos.iter().any(|step| step.pairs.is_some()));
    let mut plain = Plan::new(&tables, &location, &key);
    for step in plain.gsub.iter_mut().chain(&mut plain.gpos) {
        step.starts = None;
        step.pairs = None;
    }
    let mut actual = Vec::new();
    let mut uncached = Vec::new();
    for text in [
        "f AV To",
        "office affinity",
        "Af fl fi ff",
        "A\u{301}V",
        "a\u{00AD}b",
        "a\u{200C}\u{0301}",
        "AV To f",
        "office affinity",
    ] {
        key.text = text;
        shape(&tables, face.charmap(), &location, &key, &plan, &mut actual).expect("cached shape");
        shape(
            &tables,
            face.charmap(),
            &location,
            &key,
            &plain,
            &mut uncached,
        )
        .expect("uncached shape");
        assert_eq!(actual, uncached, "{text}");
        assert_eq!(actual, reference(&font, &location, &key), "{text}");
    }
}

#[test]
fn language_specific_forms_match_reference() {
    compare(&[
        Case {
            bytes: LATIN,
            script: *b"Latn",
            language: "ca-ES",
            rtl: false,
            vertical: false,
            text: &["col·laboració"],
        },
        Case {
            bytes: include_bytes!("../../../../web/src/fonts/NotoSans-Italic.ttf"),
            script: *b"Cyrl",
            language: "mk-MK",
            rtl: false,
            vertical: false,
            text: &["ѓгдптш"],
        },
    ]);
}

fn compare(corpus: &[Case]) {
    let mut failures = Vec::new();
    for case in corpus {
        let mut registry = FontRegistry::default();
        let id = registry
            .register(case.bytes.to_vec(), FontOrigin::User)
            .expect("font fixture");
        let face = registry.face(id).expect("registered face");
        let variation = Variation::default();
        let source = face.reference_font().expect("reference font");
        let tables = face.shaping_tables().expect("first-party font");
        for text in case.text {
            for ligatures in [true, false] {
                let language = Language::from_str(case.language).expect("valid language");
                let key = RunKey {
                    font: id,
                    variation: &variation,
                    rtl: case.rtl,
                    vertical: case.vertical,
                    script: case.script,
                    language: Some(&language),
                    ligatures,
                    numeric: NumericVariants::default(),
                    text,
                    pre: "",
                    post: "",
                };
                let location = if case.bytes.as_ptr() == VARIABLE.as_ptr() {
                    tables.location([(crate::fonts::sfnt::Tag::new(b"wght"), 733.0)])
                } else {
                    Location::default()
                };
                let plan = Plan::new(&tables, &location, &key);
                let mut actual = Vec::new();
                shape(&tables, face.charmap(), &location, &key, &plan, &mut actual).expect("shape");
                let expected = reference(&source, &location, &key);
                if actual != expected {
                    failures.push((text, ligatures, actual, expected));
                }
            }
        }
    }
    for (text, ligatures, actual, expected) in &failures {
        eprintln!("{text:?}, ligatures={ligatures}:\nactual {actual:?}\nreference {expected:?}");
    }
    assert!(
        failures.is_empty(),
        "{} reference runs differ",
        failures.len()
    );
}

pub(super) fn reference(
    font: &harfrust::Font,
    location: &Location,
    key: &RunKey<'_>,
) -> Vec<RawGlyph> {
    let font = font
        .instance_builder()
        .normalized_coords(
            location
                .coords()
                .iter()
                .map(|coord| harfrust::font::NormalizedCoord::from_bits(coord.to_bits())),
        )
        .build();
    let direction = if key.vertical {
        harfrust::Direction::TopToBottom
    } else if key.rtl {
        harfrust::Direction::RightToLeft
    } else {
        harfrust::Direction::LeftToRight
    };
    let script = harfrust::Script::from_iso15924_tag(Tag::new(&key.script));
    let language = key
        .language
        .and_then(|language| harfrust::Language::from_str(language.as_str()).ok());
    let mut features: Vec<_> = key
        .numeric
        .features()
        .map(|name| Feature::new(Tag::new(name), 1, ..))
        .collect();
    if !key.ligatures {
        features.extend(
            [b"liga", b"clig", b"dlig", b"hlig"].map(|name| Feature::new(Tag::new(name), 0, ..)),
        );
    }
    let plan = ShapePlan::new(&font, direction, script, language.as_ref(), &features);
    let mut buffer = Buffer::default();
    buffer.push_str(key.text);
    buffer.set_pre_context(key.pre);
    buffer.set_post_context(key.post);
    buffer.set_direction(direction);
    buffer.set_script(script);
    buffer.set_language(language);
    harfrust::shape(
        &ShaperFont::new(&font),
        &mut buffer,
        ShapeOptions::new().plan(Some(&plan)),
    )
    .expect("reference shape");
    buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(glyph, pos)| RawGlyph {
            id: glyph.glyph_id,
            cluster: glyph.cluster,
            advance: if key.vertical {
                -pos.y_advance
            } else {
                pos.x_advance
            },
            x_offset: pos.x_offset,
            y_offset: pos.y_offset,
        })
        .collect()
}
