//! Text of scripts that HarfRust shapes with its Universal Shaping Engine,
//! with random `GSUB`, `GPOS`, `GDEF` and `kern` tables.

use self::Slot::{
    Base, BeforeBase, Final, Halant, MedialAfter, MedialBefore, MedialBelow, Modifier, Other,
    Subjoined, VowelAbove, VowelAfter, VowelBefore, VowelBelow, VowelModifier,
};
use super::*;

/// Where a character goes in a syllable, in the order of the specification.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// A repha or a consonant with a stacker.
    BeforeBase,
    Base,
    Modifier,
    /// A halant, a sakot or an invisible stacker, which another base follows.
    Halant,
    Subjoined,
    MedialBefore,
    MedialBelow,
    MedialAfter,
    VowelBefore,
    VowelAbove,
    VowelBelow,
    VowelAfter,
    VowelModifier,
    Final,
    /// Numbers, their joiners, killers, symbols and the joiners and segments
    /// of hieroglyphs, which only text in random order has.
    Other,
}

/// The slots after the base, in their order.
const SLOTS: [Slot; 12] = [
    Modifier,
    Halant,
    Subjoined,
    MedialBefore,
    MedialBelow,
    MedialAfter,
    VowelBefore,
    VowelAbove,
    VowelBelow,
    VowelAfter,
    VowelModifier,
    Final,
];

struct Script {
    name: [u8; 4],
    tag: [u8; 4],
    rtl: bool,
    characters: &'static [(char, Slot)],
}

/// Scripts with vowel signs before the base, halants, medials, subjoined
/// consonants, rephas, numbers, hieroglyphs, and some that join like Arabic.
const SCRIPTS: [Script; 16] = [
    Script {
        name: *b"Bali",
        tag: *b"bali",
        rtl: false,
        characters: &[
            ('\u{1B13}', Base),
            ('\u{1B27}', Base),
            ('\u{1B2D}', Base),
            ('\u{1B50}', Base),
            ('\u{1B34}', Modifier),
            ('\u{1B44}', Halant),
            ('\u{1B3E}', VowelBefore),
            ('\u{1B36}', VowelAbove),
            ('\u{1B42}', VowelAbove),
            ('\u{1B38}', VowelBelow),
            ('\u{1B3B}', VowelBelow),
            ('\u{1B35}', VowelAfter),
            ('\u{1B01}', VowelModifier),
            ('\u{1B04}', VowelModifier),
            ('\u{1B03}', Final),
        ],
    },
    Script {
        name: *b"Tglg",
        tag: *b"tglg",
        rtl: false,
        characters: &[
            ('\u{1703}', Base),
            ('\u{170E}', Base),
            ('\u{1712}', VowelAbove),
            ('\u{1713}', VowelBelow),
            ('\u{1714}', VowelBelow),
            ('\u{1715}', VowelAfter),
        ],
    },
    Script {
        name: *b"Tfng",
        tag: *b"tfng",
        rtl: false,
        characters: &[
            ('\u{2D40}', Base),
            ('\u{2D4D}', Base),
            ('\u{2D5C}', Base),
            ('\u{2D6F}', Base),
            ('\u{2D7F}', Halant),
        ],
    },
    Script {
        name: *b"Java",
        tag: *b"java",
        rtl: false,
        characters: &[
            ('\u{A98F}', Base),
            ('\u{A9A4}', Base),
            ('\u{A9B3}', Modifier),
            ('\u{A9C0}', Halant),
            ('\u{A9BF}', MedialBelow),
            ('\u{A9BE}', MedialAfter),
            ('\u{A9BA}', VowelBefore),
            ('\u{A9B6}', VowelAbove),
            ('\u{A9BC}', VowelAbove),
            ('\u{A9B8}', VowelBelow),
            ('\u{A9B4}', VowelAfter),
            ('\u{A981}', VowelModifier),
        ],
    },
    Script {
        name: *b"Lana",
        tag: *b"lana",
        rtl: false,
        characters: &[
            ('\u{1A20}', Base),
            ('\u{1A26}', Base),
            ('\u{1A60}', Halant),
            ('\u{1A55}', MedialBefore),
            ('\u{1A56}', MedialBelow),
            ('\u{1A6E}', VowelBefore),
            ('\u{1A62}', VowelAbove),
            ('\u{1A65}', VowelAbove),
            ('\u{1A7A}', VowelAbove),
            ('\u{1A63}', VowelAfter),
            ('\u{1A74}', VowelModifier),
            ('\u{1A75}', VowelModifier),
        ],
    },
    Script {
        name: *b"Cakm",
        tag: *b"cakm",
        rtl: false,
        characters: &[
            ('\u{11103}', Base),
            ('\u{11107}', Base),
            ('\u{11134}', Modifier),
            ('\u{11133}', Halant),
            ('\u{1112C}', VowelBefore),
            ('\u{1112A}', VowelAbove),
            ('\u{11127}', VowelBelow),
            ('\u{11100}', VowelModifier),
            ('\u{11101}', VowelModifier),
        ],
    },
    Script {
        name: *b"Tibt",
        tag: *b"tibt",
        rtl: false,
        characters: &[
            ('\u{0F40}', Base),
            ('\u{0F42}', Base),
            ('\u{0F71}', Modifier),
            ('\u{0F90}', Subjoined),
            ('\u{0F92}', Subjoined),
            ('\u{0F74}', VowelAbove),
            ('\u{0F72}', VowelBelow),
            ('\u{0F7E}', VowelModifier),
        ],
    },
    Script {
        name: *b"Bugi",
        tag: *b"bugi",
        rtl: false,
        characters: &[
            ('\u{1A00}', Base),
            ('\u{1A01}', Base),
            ('\u{1A19}', VowelBefore),
            ('\u{1A17}', VowelAbove),
            ('\u{1A18}', VowelAbove),
            ('\u{1A1B}', VowelAbove),
        ],
    },
    Script {
        name: *b"Nkoo",
        tag: *b"nko ",
        rtl: true,
        characters: &[
            ('\u{07CA}', Base),
            ('\u{07D3}', Base),
            ('\u{07D8}', Base),
            ('\u{07EB}', VowelModifier),
            ('\u{07F3}', VowelModifier),
        ],
    },
    Script {
        name: *b"Mong",
        tag: *b"mong",
        rtl: false,
        characters: &[
            ('\u{1820}', Base),
            ('\u{1828}', Base),
            ('\u{1832}', Base),
            ('\u{18A9}', Modifier),
        ],
    },
    Script {
        name: *b"Phag",
        tag: *b"phag",
        rtl: false,
        characters: &[
            ('\u{A840}', Base),
            ('\u{A841}', Base),
            ('\u{A856}', Base),
            ('\u{A85D}', Base),
            ('\u{A872}', Base),
        ],
    },
    Script {
        name: *b"Brah",
        tag: *b"brah",
        rtl: false,
        characters: &[
            ('-', Other),
            ('\u{B2}', Other),
            ('\u{11000}', VowelModifier),
            ('\u{11001}', VowelModifier),
            ('\u{11003}', BeforeBase),
            ('\u{11013}', Base),
            ('\u{11027}', Base),
            ('\u{11038}', VowelAbove),
            ('\u{11046}', Halant),
            ('\u{11052}', Other),
            ('\u{11053}', Other),
            ('\u{1107F}', Other),
        ],
    },
    Script {
        name: *b"Shrd",
        tag: *b"shrd",
        rtl: false,
        characters: &[
            ('\u{11180}', VowelModifier),
            ('\u{11191}', Base),
            ('\u{11192}', Base),
            ('\u{111B3}', VowelAfter),
            ('\u{111B4}', VowelBefore),
            ('\u{111B6}', VowelBelow),
            ('\u{111BC}', VowelAbove),
            ('\u{111C0}', Halant),
            ('\u{111C2}', BeforeBase),
            ('\u{111C9}', Final),
            ('\u{111CA}', Modifier),
        ],
    },
    Script {
        name: *b"Batk",
        tag: *b"batk",
        rtl: false,
        characters: &[
            ('\u{1BC0}', Base),
            ('\u{1BC1}', Base),
            ('\u{1BE6}', Modifier),
            ('\u{1BE7}', VowelAfter),
            ('\u{1BEA}', VowelAfter),
            ('\u{1BF0}', Final),
            ('\u{1BF1}', Final),
            ('\u{1BF2}', Other),
        ],
    },
    Script {
        name: *b"Sinh",
        tag: *b"sinh",
        rtl: false,
        characters: &[
            ('\u{0D82}', VowelModifier),
            ('\u{0D9A}', Base),
            ('\u{0DA9}', Base),
            ('\u{0DCA}', Halant),
            ('\u{0DCF}', VowelAfter),
            ('\u{0DD9}', VowelBefore),
        ],
    },
    Script {
        name: *b"Egyp",
        tag: *b"egyp",
        rtl: false,
        characters: &[
            ('\u{13000}', Base),
            ('\u{13001}', Base),
            ('\u{13430}', Other),
            ('\u{13437}', Other),
            ('\u{13438}', Other),
            ('\u{13440}', Other),
            ('\u{13447}', Other),
        ],
    },
];

/// Default ignorable characters between the others, and the glyphs of some
/// of them, which the lookups are about: the joiners, the combining grapheme
/// joiner and, in Mongolian, the free variation selectors.
const JOINERS: [(char, Option<u16>); 3] = [
    ('\u{200C}', Some(100)),
    ('\u{200D}', Some(101)),
    ('\u{34F}', None),
];

const SELECTORS: [(char, Option<u16>); 4] = [
    ('\u{180B}', Some(60)),
    ('\u{180C}', None),
    ('\u{180D}', None),
    ('\u{180F}', Some(61)),
];

const SUBSTITUTIONS: [&[u8; 4]; 24] = [
    b"abvf", b"abvs", b"akhn", b"blwf", b"blws", b"calt", b"ccmp", b"cjct", b"half", b"haln",
    b"liga", b"locl", b"nukt", b"pref", b"pres", b"pstf", b"psts", b"rclt", b"rkrf", b"rlig",
    b"rphf", b"test", b"vatu", b"vert",
];

/// The features of the forms of letters. A font has one of them, as HarfRust
/// takes alternates by the bits of all that share a lookup.
const FORMS: [&[u8; 4]; 4] = [b"fina", b"init", b"isol", b"medi"];

const POSITIONING: [&[u8; 4]; 7] = [
    b"abvm", b"blwm", b"dist", b"kern", b"mark", b"mkmk", b"test",
];

impl Script {
    fn of(&self, slot: Slot) -> Vec<char> {
        self.characters
            .iter()
            .filter(|(_, other)| *other == slot)
            .map(|(character, _)| *character)
            .collect()
    }

    /// The default ignorable characters of the texts.
    fn ignorables(&self) -> Vec<(char, Option<u16>)> {
        let mut ignorables = JOINERS.to_vec();
        if self.name == *b"Mong" {
            ignorables.extend(SELECTORS);
        }
        ignorables
    }

    /// Syllables in the order of the specification, with some default
    /// ignorable characters between their characters, or characters in
    /// random order, which make the broken clusters and other syllables of
    /// the grammar.
    fn text(&self, random: &mut Random) -> String {
        if random.one_in(4) {
            return (0..1 + random.below(8))
                .map(|_| random.pick(self.characters).0)
                .collect();
        }
        let bases = self.of(Base);
        let before = self.of(BeforeBase);
        let ignorables = self.ignorables();
        let mut text = String::new();
        let push = |text: &mut String, character, random: &mut Random| {
            text.push(character);
            if random.one_in(6) {
                text.push(random.pick(&ignorables).0);
            }
        };
        for _ in 0..1 + random.below(4) {
            if !before.is_empty() && random.one_in(3) {
                push(&mut text, random.pick(&before), random);
            }
            push(&mut text, random.pick(&bases), random);
            for slot in SLOTS {
                let characters = self.of(slot);
                if characters.is_empty() || !random.one_in(3) {
                    continue;
                }
                push(&mut text, random.pick(&characters), random);
                if slot == Halant {
                    push(&mut text, random.pick(&bases), random);
                }
            }
        }
        text
    }

    /// The glyphs of the characters: marks that do not take space have the
    /// glyphs of marks, and others those of letters. The space shows the
    /// default ignorable characters.
    fn glyphs(&self) -> Vec<(char, u16)> {
        let charmap = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
        let letters = LETTERS.map(|letter| charmap.map(letter).unwrap().to_u32() as u16);
        let space = (' ', charmap.map(' ').unwrap().to_u32() as u16);
        let mut characters: Vec<_> = self
            .characters
            .iter()
            .enumerate()
            .map(|(index, &(character, _))| {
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
            .chain(
                self.ignorables()
                    .into_iter()
                    .filter_map(|(character, glyph)| Some((character, glyph?))),
            )
            .collect();
        characters.sort_unstable();
        characters
    }
}

/// The font and the runs of a random case: one script, with random tables.
fn case(seed: u64) -> (Vec<u8>, Vec<Run>) {
    let charmap = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
    let mut glyphs: Vec<_> = LETTERS
        .iter()
        .map(|&letter| charmap.map(letter).unwrap().to_u32() as u16)
        .collect();
    glyphs.extend([60, 61, 62, 100, 101]);
    let points = points();
    let random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut generator = Generator::new(random, glyphs);
    generator.marks = MARKS.map(|(_, glyph)| glyph).to_vec();
    let script = &SCRIPTS[generator.random.below(SCRIPTS.len())];
    let varied = generator.random.one_in(3);
    let vertical = !generator.random.one_in(3);
    // HarfRust shapes the script with its default shaper if the font has it
    // only under `DFLT` or `latn`.
    let names: &[&[u8; 4]] = match generator.random.below(5) {
        0 => &[b"DFLT"],
        1 => &[b"DFLT", b"latn"],
        2 => &[b"DFLT", &script.tag],
        _ => &[&script.tag],
    };
    let mut tables = Vec::new();
    if !generator.random.one_in(5) {
        tables.push((b"GDEF", generator.definitions()));
    }
    if !generator.random.one_in(5) {
        let mut tags = SUBSTITUTIONS.to_vec();
        tags.push(generator.random.pick(&FORMS));
        tags.sort_unstable();
        let varied = generator.random.one_in(3);
        let layout = generator.layout_for(false, &tags, names, varied);
        tables.push((b"GSUB", layout));
    }
    if generator.random.one_in(4) {
        tables.push((b"kern", generator.kerning()));
    } else {
        let varied = generator.random.one_in(3);
        let layout = generator.layout_for(true, &POSITIONING, names, varied);
        tables.push((b"GPOS", layout));
    }
    if !varied && generator.random.one_in(2) {
        tables.push((b"gvar", generator.metric_variations(&points)));
    }
    if generator.random.one_in(3) {
        tables.push((b"VVAR", generator.vertical_variations(points.len())));
    }
    if generator.random.one_in(4) {
        tables.push((b"VORG", generator.vertical_origins()));
    }
    let random = &mut generator.random;
    let runs = (0..6)
        .map(|_| {
            let vertical = random.one_in(3);
            Run {
                text: script.text(random),
                script: script.name,
                rtl: script.rtl && !vertical,
                vertical,
                ligatures: !random.one_in(3),
                language: random.pick(&["en", "de"]),
                weight: random.pick(&[300.0, 400.0, 550.0, 800.0]),
            }
        })
        .collect();
    (font_for(&tables, varied, vertical, &script.glyphs()), runs)
}

/// A required feature that HarfRust applies before it finds the syllables,
/// here `vert` in horizontal text, can take a consonant apart. A vowel sign
/// before the base then goes before the second glyph, which starts a syllable
/// of its own.
#[test]
fn required_feature_before_syllables_shapes_like_harfrust() {
    let script = SCRIPTS
        .iter()
        .find(|script| script.name == *b"Bali")
        .unwrap();
    let characters = script.glyphs();
    let glyph = |character| {
        characters
            .iter()
            .find_map(|&(c, glyph)| (c == character).then_some(glyph))
            .unwrap()
    };
    let consonant = glyph('\u{1B13}');
    let tag = |tag: &[u8; 4]| {
        [
            u16::from_be_bytes([tag[0], tag[1]]),
            u16::from_be_bytes([tag[2], tag[3]]),
        ]
    };
    let mut subtable = Table::new(&[1]);
    subtable.link(Table::new(&[1, 1, consonant]).finish());
    subtable.extend(&[1]);
    subtable.link(Table::new(&[2, consonant, 60]).finish());
    let mut lookup = Table::new(&[2, 0, 1]);
    lookup.link(subtable.finish());
    let mut lookups = Table::new(&[1]);
    lookups.link(lookup.finish());
    let mut features = Table::new(&[1]);
    features.extend(&tag(b"vert"));
    features.link(Table::new(&[0, 1, 0]).finish());
    let mut system = Table::default();
    system.link(Table::new(&[0, 0, 0]).finish());
    system.extend(&[0]);
    let mut scripts = Table::new(&[1]);
    scripts.extend(&tag(b"bali"));
    scripts.link(system.finish());
    let mut layout = Table::new(&[1, 0]);
    layout.link(scripts.finish());
    layout.link(features.finish());
    layout.link(lookups.finish());
    let font = font_for(&[(b"GSUB", layout.finish())], false, false, &characters);
    let runs: Vec<_> = ["\u{1B13}\u{1B3E}", "\u{1B13}\u{1B44}\u{1B13}\u{1B3E}"]
        .into_iter()
        .map(|text| Run {
            text: text.to_owned(),
            script: script.name,
            rtl: false,
            vertical: false,
            ligatures: true,
            language: "en",
            weight: 400.0,
        })
        .collect();
    assert_eq!(differences(&font, &runs), Vec::<String>::new());
}

/// Shapes the random cases of `seeds` like HarfRust. The seeds are split over
/// several tests, which run in parallel.
fn assert_cases_shape_like_harfrust(seeds: std::ops::RangeInclusive<u64>) {
    let mut failures = Vec::new();
    for seed in seeds {
        let (font, runs) = case(seed);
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

#[test]
fn universal_scripts_shape_text_like_harfrust_from_seed_1() {
    assert_cases_shape_like_harfrust(1..=1000);
}

#[test]
fn universal_scripts_shape_text_like_harfrust_from_seed_1001() {
    assert_cases_shape_like_harfrust(1001..=2000);
}

#[test]
fn universal_scripts_shape_text_like_harfrust_from_seed_2001() {
    assert_cases_shape_like_harfrust(2001..=3000);
}

/// Seed 3362 has a mark that attaches to a ligature whose number HarfRust
/// has already given to another one.
#[test]
fn universal_scripts_shape_text_like_harfrust_from_seed_3001() {
    assert_cases_shape_like_harfrust(3001..=4000);
}
