//! Syllables without a base, which HarfRust writes on a dotted circle, in
//! text of the Indic, Khmer, Myanmar and Universal shapers.

use super::syllables::{self, Grammar};
use super::*;

const DEVANAGARI: &[u8] =
    include_bytes!("../../../../fixtures/fonts/NotoSansDevanagari-Subset.ttf");
const BENGALI: &[u8] = include_bytes!("../../../../fixtures/fonts/shaping/Bengali.ttf");
const KHMER: &[u8] = include_bytes!("../../../../fixtures/fonts/shaping/Khmer.ttf");
const MYANMAR: &[u8] = include_bytes!("../../../../fixtures/fonts/shaping/Myanmar.ttf");

/// A script, a font for it and texts with syllables without a base: signs at
/// the start of the text, after a space, after a syllable that they do not
/// fit in and after a repha.
struct Broken {
    script: [u8; 4],
    font: &'static [u8],
    texts: &'static [&'static str],
    /// Texts whose order depends on the forms that the font gives the
    /// letters, like a repha or a conjunct before a pre-base matra.
    forms: &'static [&'static str],
}

const BROKEN: [Broken; 4] = [
    Broken {
        script: *b"Deva",
        font: DEVANAGARI,
        texts: &[
            "\u{093F}",
            " \u{093F}",
            "\u{0915}\u{0902}\u{093F}",
            "\u{094D}",
            "\u{0902}",
            "\u{0915}\u{093F} \u{0941}\u{0902}",
            "\u{0928}\u{092E}\u{0938}\u{094D}\u{0924}\u{0947} \u{0947}",
        ],
        forms: &["\u{0915}\u{094D}\u{093F}", "\u{0930}\u{094D}\u{093F}"],
    },
    Broken {
        script: *b"Beng",
        font: BENGALI,
        texts: &[
            "\u{09BF}",
            " \u{09C7}",
            "\u{0995}\u{0982}\u{09BF}",
            "\u{09CD}",
            "\u{0982}",
            "\u{09BE}",
            "\u{09AC}\u{09BE}\u{0982}\u{09B2}\u{09BE} \u{09BE}",
        ],
        forms: &["\u{0995}\u{09CD}\u{09BE}", "\u{09B0}\u{09CD}\u{09BF}"],
    },
    Broken {
        script: *b"Khmr",
        font: KHMER,
        texts: &[
            "\u{17B6}",
            " \u{17B6}",
            "\u{17B7}",
            "\u{17C6}",
            "\u{17D2}",
            "\u{17C2}",
            "\u{1780}\u{17B6}\u{17B6}",
            "\u{1780}\u{17B7}\u{17B7}",
            "\u{179F}\u{17BD} \u{17B8}",
        ],
        forms: &[
            "\u{1780}\u{17D2}\u{1780}\u{17B7}\u{17B7}",
            "\u{179F}\u{17BD}\u{179F}\u{17D2}\u{178F}\u{17B8} \u{17B8}",
        ],
    },
    Broken {
        script: *b"Mymr",
        font: MYANMAR,
        texts: &[
            "\u{102B}",
            " \u{102F}",
            " \u{102B}",
            "\u{102D}",
            "\u{1039}",
            "\u{1031}",
            "\u{103C}",
            "\u{1000}\u{102B}\u{102F}",
            "\u{1000}\u{1038}\u{102D}",
            "\u{1019}\u{103C}\u{1014}\u{103A}\u{1019}\u{102C} \u{102C}",
        ],
        forms: &[],
    },
];

impl Broken {
    fn grammar(&self) -> Grammar {
        match &self.script {
            b"Khmr" => Grammar::Khmer,
            b"Mymr" => Grammar::Myanmar,
            _ => Grammar::Indic,
        }
    }
}

/// Each text has a syllable that HarfRust calls broken.
#[test]
fn texts_have_broken_syllables() {
    for broken in &BROKEN {
        for text in broken.texts.iter().chain(broken.forms) {
            let syllables = syllables::broken(broken.grammar(), text.chars());
            assert!(!syllables.is_empty(), "{text:?} has no broken syllable");
        }
    }
}

#[test]
fn broken_syllables_in_fonts_shape_like_harfrust() {
    let mut failures = Vec::new();
    for broken in &BROKEN {
        let runs: Vec<_> = broken
            .texts
            .iter()
            .chain(broken.forms)
            .flat_map(|text| runs(text, &[broken.script]))
            .collect();
        failures.extend(differences(broken.font, &runs));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The texts of [`BROKEN`] in fonts without tables to shape them, with and
/// without a dotted circle. The circle has no class, also where `GDEF` calls
/// its glyph a mark, so it keeps its width where marks lose theirs.
#[test]
fn broken_syllables_shape_like_harfrust_without_layout_tables() {
    let charmap = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
    let letters = LETTERS.map(|letter| charmap.map(letter).unwrap().to_u32() as u16);
    let circle = letters[0];
    let mut failures = Vec::new();
    for broken in &BROKEN {
        let mut characters: Vec<_> = broken
            .texts
            .iter()
            .flat_map(|text| text.chars())
            .chain([' '])
            .collect();
        characters.sort_unstable();
        characters.dedup();
        let mut characters: Vec<_> = characters
            .into_iter()
            .enumerate()
            .map(|(index, character)| {
                let glyph = if crate::text::unicode::category(character).is_mark() {
                    MARKS[index % MARKS.len()].1
                } else {
                    letters[1 + index % (letters.len() - 1)]
                };
                (character, glyph)
            })
            .collect();
        let runs: Vec<_> = broken
            .texts
            .iter()
            .flat_map(|text| runs(text, &[broken.script]))
            .collect();
        failures.extend(differences(&font_for(&[], false, true, &characters), &runs));
        characters.push((scripts::DOTTED_CIRCLE, circle));
        characters.sort_unstable();
        for tables in [vec![], vec![(b"GDEF", definitions_with_mark(circle))]] {
            failures.extend(differences(
                &font_for(&tables, false, true, &characters),
                &runs,
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A script of the Universal Shaping Engine: its bases, a repha if it has
/// one, and signs that need a base.
struct Universal {
    name: [u8; 4],
    tag: [u8; 4],
    bases: &'static [char],
    repha: Option<char>,
    signs: &'static [char],
}

const UNIVERSAL: [Universal; 7] = [
    Universal {
        name: *b"Bali",
        tag: *b"bali",
        bases: &['\u{1B13}', '\u{1B27}', '\u{1B2D}'],
        repha: None,
        signs: &[
            '\u{1B34}', '\u{1B44}', '\u{1B3E}', '\u{1B36}', '\u{1B38}', '\u{1B35}', '\u{1B01}',
            '\u{1B03}',
        ],
    },
    Universal {
        name: *b"Java",
        tag: *b"java",
        bases: &['\u{A98F}', '\u{A9A4}'],
        repha: None,
        signs: &[
            '\u{A9B3}', '\u{A9C0}', '\u{A9BF}', '\u{A9BE}', '\u{A9BA}', '\u{A9B6}', '\u{A9B8}',
            '\u{A9B4}', '\u{A981}',
        ],
    },
    Universal {
        name: *b"Cakm",
        tag: *b"cakm",
        bases: &['\u{11103}', '\u{11107}'],
        repha: None,
        signs: &[
            '\u{11134}',
            '\u{11133}',
            '\u{1112C}',
            '\u{1112A}',
            '\u{11127}',
            '\u{11100}',
        ],
    },
    Universal {
        name: *b"Tibt",
        tag: *b"tibt",
        bases: &['\u{0F40}', '\u{0F42}'],
        repha: None,
        signs: &['\u{0F71}', '\u{0F90}', '\u{0F74}', '\u{0F72}', '\u{0F7E}'],
    },
    Universal {
        name: *b"Lana",
        tag: *b"lana",
        bases: &['\u{1A20}', '\u{1A26}'],
        repha: None,
        signs: &[
            '\u{1A60}', '\u{1A55}', '\u{1A56}', '\u{1A6E}', '\u{1A62}', '\u{1A63}', '\u{1A74}',
        ],
    },
    Universal {
        name: *b"Bugi",
        tag: *b"bugi",
        bases: &['\u{1A00}', '\u{1A01}'],
        repha: None,
        signs: &['\u{1A19}', '\u{1A17}', '\u{1A18}', '\u{1A1B}'],
    },
    Universal {
        name: *b"Gonm",
        tag: *b"gonm",
        bases: &['\u{11D0C}', '\u{11D0D}'],
        repha: Some('\u{11D46}'),
        signs: &[
            '\u{11D31}',
            '\u{11D34}',
            '\u{11D3A}',
            '\u{11D40}',
            '\u{11D42}',
            '\u{11D45}',
            '\u{11D47}',
        ],
    },
];

/// The features of random `GSUB` tables for [`UNIVERSAL`]. Without those that
/// HarfRust applies before it finds the syllables, which the shaper then
/// finds again with a simpler grammar.
const SUBSTITUTIONS: [&[u8; 4]; 19] = [
    b"abvf", b"abvs", b"akhn", b"blwf", b"blws", b"ccmp", b"cjct", b"half", b"haln", b"locl",
    b"nukt", b"pref", b"pres", b"pstf", b"psts", b"rkrf", b"rlig", b"rphf", b"vatu",
];

const FORMS: [&[u8; 4]; 4] = [b"fina", b"init", b"isol", b"medi"];

const POSITIONING: [&[u8; 4]; 7] = [
    b"abvm", b"blwm", b"dist", b"kern", b"mark", b"mkmk", b"test",
];

impl Universal {
    /// A sign or a repha without a base at the start of the text, then
    /// syllables of a base and a sign.
    fn text(&self, random: &mut Random) -> String {
        let mut text = String::new();
        let repha = self.repha.filter(|_| random.one_in(2));
        text.extend(repha);
        if repha.is_none() || !random.one_in(3) {
            text.push(random.pick(self.signs));
        }
        for _ in 0..random.below(3) {
            text.push(random.pick(self.bases));
            if random.one_in(2) {
                text.push(random.pick(self.signs));
            }
        }
        text
    }

    /// The glyphs of the characters, with a dotted circle if the font has
    /// one: marks that do not take space have the glyphs of marks, and
    /// others those of letters.
    fn glyphs(&self, circle: bool) -> Vec<(char, u16)> {
        let charmap = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
        let letters = LETTERS.map(|letter| charmap.map(letter).unwrap().to_u32() as u16);
        let space = (' ', charmap.map(' ').unwrap().to_u32() as u16);
        let mut characters: Vec<_> = self
            .bases
            .iter()
            .chain(&self.repha)
            .chain(self.signs)
            .chain(circle.then_some(&scripts::DOTTED_CIRCLE))
            .enumerate()
            .map(|(index, &character)| {
                let mark = crate::text::unicode::category(character)
                    == crate::text::unicode::Category::NonspacingMark;
                let glyph = if mark {
                    MARKS[index % MARKS.len()].1
                } else {
                    letters[index % letters.len()]
                };
                (character, glyph)
            })
            .chain([space])
            .collect();
        characters.sort_unstable();
        characters
    }
}

/// The font and the runs of a random case: one script of [`UNIVERSAL`], with
/// random tables.
fn universal_case(seed: u64) -> (Vec<u8>, Vec<Run>) {
    let charmap = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
    let mut glyphs: Vec<_> = LETTERS
        .iter()
        .map(|&letter| charmap.map(letter).unwrap().to_u32() as u16)
        .collect();
    glyphs.extend([60, 61, 62, 100, 101]);
    let random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut generator = Generator::new(random, glyphs);
    generator.marks = MARKS.map(|(_, glyph)| glyph).to_vec();
    let script = &UNIVERSAL[generator.random.below(UNIVERSAL.len())];
    let circle = !generator.random.one_in(4);
    // HarfRust shapes the script with its default shaper if the font has it
    // only under `DFLT`, which writes no dotted circles.
    let names: &[&[u8; 4]] = match generator.random.below(5) {
        0 => &[b"DFLT"],
        1 => &[b"DFLT", &script.tag],
        _ => &[&script.tag],
    };
    let mut tables = Vec::new();
    if !generator.random.one_in(4) {
        tables.push((b"GDEF", generator.definitions()));
    }
    if !generator.random.one_in(5) {
        let mut tags = SUBSTITUTIONS.to_vec();
        tags.push(generator.random.pick(&FORMS));
        tags.sort_unstable();
        let varied = generator.random.one_in(3);
        tables.push((b"GSUB", generator.layout_for(false, &tags, names, varied)));
    }
    if generator.random.one_in(4) {
        tables.push((b"kern", generator.kerning()));
    } else {
        let varied = generator.random.one_in(3);
        let layout = generator.layout_for(true, &POSITIONING, names, varied);
        tables.push((b"GPOS", layout));
    }
    let random = &mut generator.random;
    let runs = (0..6)
        .map(|_| Run {
            text: script.text(random),
            script: script.name,
            rtl: false,
            vertical: random.one_in(3),
            ligatures: !random.one_in(3),
            language: random.pick(&["en", "de"]),
            weight: 400.0,
        })
        .collect();
    (font_for(&tables, false, true, &script.glyphs(circle)), runs)
}

#[test]
fn broken_universal_syllables_shape_like_harfrust() {
    let mut failures = Vec::new();
    for seed in 1..=1000u64 {
        let (font, runs) = universal_case(seed);
        for difference in differences(&font, &runs) {
            failures.push(format!("seed {seed}, {difference}"));
        }
    }
    failures.sort_by_key(String::len);
    for failure in failures.iter().take(24) {
        eprintln!("{failure}");
    }
    assert!(failures.is_empty(), "{} runs differ", failures.len());
}

/// HarfRust skips a zero width non-joiner before a mark when it finds the
/// syllables, so the mark after it belongs to the syllable before and gets no
/// dotted circle.
#[test]
fn marks_after_a_non_joiner_get_no_dotted_circle() {
    let mut failures = Vec::new();
    for script in &UNIVERSAL {
        let runs: Vec<_> = script
            .signs
            .iter()
            // HarfRust moves a pre-base sign before the base in front of the
            // non-joiner, which the shaper does not yet.
            .filter(|&&sign| scripts::role(sign) != scripts::Role::PreBase)
            .map(|&sign| Run {
                text: format!("{}\u{200C}{sign}", script.bases[0]),
                script: script.name,
                rtl: false,
                // HarfRust places the hidden non-joiner in vertical text,
                // which the shaper does not yet.
                vertical: false,
                ligatures: true,
                language: "en",
                weight: 400.0,
            })
            .collect();
        let font = font_for(&[], false, false, &script.glyphs(true));
        failures.extend(differences(&font, &runs));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
