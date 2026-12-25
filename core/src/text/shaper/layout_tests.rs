//! Random GSUB, GPOS, GDEF and kern tables shape text like HarfRust.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "the tests build valid font tables"
)]

use super::features::Plan;
use super::tests::reference;
use super::*;
use crate::fonts::sfnt::glyf::{Glyph as Glyf, Loca};
use crate::fonts::sfnt::{FontRef, Tag, UnicodeMap};
use crate::text::fonts::{FontOrigin, FontRegistry, Variation};
use crate::text::run_cache::RawGlyph;
use crate::text::style::NumericVariants;

use super::random_tables::{Generator, Random, Table};

#[path = "syllabic_tests.rs"]
mod syllabic_tests;
#[path = "universal_tests.rs"]
mod universal_tests;

const SOURCE: &[u8] = include_bytes!("../../../../fixtures/fonts/OpenSans-Variable-Subset.ttf");
/// The characters of the texts; their glyphs are what the lookups are about.
const LETTERS: [char; 8] = ['a', 'b', 'd', 'e', 'g', 'h', 'n', 'o'];

/// Marks above and below, with glyphs the source uses for something else.
const MARKS: [(char, u16); 3] = [('\u{301}', 44), ('\u{308}', 45), ('\u{323}', 46)];

/// Default ignorable characters: joiners, a combining grapheme joiner and a
/// Mongolian free variation selector, which substitutions do not skip, and a
/// word joiner. Some have glyphs that the lookups are about.
const IGNORABLES: [(char, Option<u16>); 5] = [
    ('\u{200C}', Some(100)),
    ('\u{200D}', Some(101)),
    ('\u{34F}', Some(60)),
    ('\u{180B}', None),
    ('\u{2060}', None),
];

/// `SOURCE` with other `tables`. Its glyphs keep their outlines in all weights,
/// unless the font is `varied`.
fn font(tables: &[(&[u8; 4], Vec<u8>)], varied: bool, vertical: bool) -> Vec<u8> {
    font_for(tables, varied, vertical, &characters())
}

/// Like [`font`], for other `characters` and their glyphs.
fn font_for(
    tables: &[(&[u8; 4], Vec<u8>)],
    varied: bool,
    vertical: bool,
    characters: &[(char, u16)],
) -> Vec<u8> {
    let source = FontRef::new(SOURCE).unwrap();
    let mut kept = vec![
        b"OS/2", b"avar", b"fvar", b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp", b"name",
        b"post",
    ];
    if varied {
        kept.extend([b"HVAR", b"gvar"]);
    }
    let kept = kept
        .into_iter()
        .filter(|tag| tables.iter().all(|(other, _)| other != tag))
        .map(|tag| (tag, source.table_data(Tag::new(tag)).unwrap().to_vec()));
    let mut all: Vec<_> = kept.chain(tables.iter().cloned()).collect();
    all.push((b"cmap", character_map(characters)));
    if vertical {
        let vertical: Vec<_> = (0..source.num_glyphs() as u16)
            .flat_map(|glyph| [1800 + 3 * glyph, 200 + glyph])
            .collect();
        let mut header = [0; 18];
        header[0] = 1;
        header[17] = source.num_glyphs() as u16;
        all.push((b"vhea", Table::new(&header).finish()));
        all.push((b"vmtx", Table::new(&vertical).finish()));
    }
    all.sort_unstable_by_key(|(tag, _)| **tag);
    let mut font = Table::new(&[1, 0, all.len() as u16, 0, 0, 0]).finish();
    let mut offset = font.len() + 16 * all.len();
    for (tag, data) in &all {
        font.extend(*tag);
        for value in [0, offset as u32, data.len() as u32] {
            font.extend(value.to_be_bytes());
        }
        offset += data.len().next_multiple_of(4);
    }
    for (_, data) in &all {
        font.extend(data);
        font.resize(font.len().next_multiple_of(4), 0);
    }
    font
}

/// How many points the glyphs of `SOURCE` have, or components.
fn points() -> Vec<u16> {
    let source = FontRef::new(SOURCE).unwrap();
    let long = source.head().unwrap().index_to_loc_format() == 1;
    let loca = Loca::read(source.table_data(Tag::new(b"loca")).unwrap(), long).unwrap();
    let glyf = source.table_data(Tag::new(b"glyf")).unwrap();
    (0..source.num_glyphs())
        .map(|glyph| match loca.glyph(glyph, glyf).unwrap() {
            None => 0,
            Some(Glyf::Simple(glyph)) => glyph.point_count() as u16,
            Some(Glyf::Composite(glyph)) => glyph.components().count() as u16,
        })
        .collect()
}

/// The characters of the texts and their glyphs, in sorted order.
fn characters() -> Vec<(char, u16)> {
    let source = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
    let letters = LETTERS.map(|letter| (letter, source.map(letter).unwrap().to_u32() as u16));
    let ignorables = IGNORABLES
        .iter()
        .filter_map(|&(character, glyph)| Some((character, glyph?)));
    let mut characters: Vec<_> = letters.into_iter().chain(MARKS).chain(ignorables).collect();
    characters.sort_unstable();
    characters
}

/// A `cmap` table for `characters`, in sorted order.
fn character_map(characters: &[(char, u16)]) -> Vec<u8> {
    let mut map = Table::new(&[0, 1, 3, 10, 0, 12, 12, 0]).finish();
    let count = characters.len() as u32;
    for value in [16 + 12 * count, 0, count] {
        map.extend(value.to_be_bytes());
    }
    for &(character, glyph) in characters {
        for value in [character.into(), character.into(), u32::from(glyph)] {
            map.extend(value.to_be_bytes());
        }
    }
    map
}

struct Run {
    text: String,
    script: [u8; 4],
    rtl: bool,
    vertical: bool,
    ligatures: bool,
    language: &'static str,
    weight: f32,
}

/// Shapes the runs in both ways the engine can and compares with HarfRust.
fn differences(font: &[u8], runs: &[Run]) -> Vec<String> {
    let mut registry = FontRegistry::default();
    let id = registry.register(font.to_vec(), FontOrigin::User).unwrap();
    let face = registry.face(id).unwrap();
    let source = face.reference_font().unwrap();
    let tables = face.shaping_tables().unwrap();
    let (fast, data) = face.shaping_face().unwrap();
    let charmap = face.charmap();
    let variation = Variation::default();
    let mut scratch = ShaperScratch::default();
    let mut differences = Vec::new();
    for run in runs {
        let language = Language::from_str(run.language).unwrap();
        let key = RunKey {
            font: id,
            variation: &variation,
            rtl: run.rtl,
            vertical: run.vertical,
            script: run.script,
            language: Some(&language),
            ligatures: run.ligatures,
            numeric: NumericVariants::default(),
            text: &run.text,
            pre: "",
            post: "",
        };
        let location = tables.location([(Tag::new(b"wght"), run.weight)]);
        let expected = reference(&source, &location, &key);
        if expected.len() > 4 * run.text.chars().count() {
            // Text can grow without end, which both stop in their own way.
            continue;
        }
        let mut plain = Vec::new();
        let plan = Plan::new(&tables, &location, &key);
        shape(&tables, charmap, &location, &key, &plan, &mut plain).unwrap();
        let mut cached = Vec::new();
        let plan = Plan::from_face(fast, data, &location, &key);
        shape_fast(
            fast,
            data,
            charmap,
            &location,
            &key,
            &plan,
            &mut scratch,
            &mut cached,
        )
        .unwrap();
        for (name, actual) in [("plain", plain), ("cached", cached)] {
            if actual != expected {
                let [actual, expected] = [&actual, &expected].map(|glyphs| {
                    glyphs.iter().fold(String::new(), |text, glyph| {
                        let RawGlyph {
                            id,
                            cluster,
                            advance,
                            x_offset,
                            y_offset,
                        } = glyph;
                        text + &format!(" {id}@{cluster} {advance} ({x_offset}, {y_offset})")
                    })
                });
                differences.push(format!(
                    "{name}: {:?} {} rtl {} vertical {} ligatures {} {} {}\n  ours{actual}\n  want{expected}",
                    run.text,
                    run.script.escape_ascii(),
                    run.rtl,
                    run.vertical,
                    run.ligatures,
                    run.language,
                    run.weight,
                ));
            }
        }
    }
    differences
}

/// The tables, whether the font is varied and has vertical metrics, its
/// characters and the runs of a random case.
type Case = (
    Vec<(&'static [u8; 4], Vec<u8>)>,
    bool,
    bool,
    Vec<(char, u16)>,
    Vec<Run>,
);

fn random_case(seed: u64) -> Case {
    let charmap = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
    let mut glyphs: Vec<_> = LETTERS
        .iter()
        .map(|&letter| charmap.map(letter).unwrap().to_u32() as u16)
        .collect();
    glyphs.extend([60, 61, 62, 100, 101]);
    let points = points();
    let random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut generator = Generator::new(random, glyphs);
    let kerning = generator.random.one_in(4);
    let varied = generator.random.one_in(3);
    let vertical = !generator.random.one_in(3);
    let mut characters = LETTERS.to_vec();
    characters.extend(MARKS.map(|(mark, _)| mark));
    characters.extend(IGNORABLES.map(|(character, _)| character));
    // Without a space, the glyphs of default ignorable characters go.
    let mut mapped = self::characters();
    if generator.random.one_in(2) {
        mapped.push((' ', charmap.map(' ').unwrap().to_u32() as u16));
        mapped.sort_unstable();
    }
    generator.marks = MARKS.map(|(_, glyph)| glyph).to_vec();
    let mut tables = Vec::new();
    if !generator.random.one_in(5) {
        tables.push((b"GDEF", generator.definitions()));
    }
    if !generator.random.one_in(5) {
        tables.push((b"GSUB", generator.layout(false)));
    }
    if kerning {
        tables.push((b"kern", generator.kerning()));
    } else {
        tables.push((b"GPOS", generator.layout(true)));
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
    let runs: Vec<_> = (0..6)
        .map(|_| {
            let (script, rtl, vertical) = random.pick(&[
                (*b"Latn", false, false),
                (*b"Latn", false, false),
                (*b"Hebr", true, false),
                (*b"Hani", false, true),
            ]);
            let length = 1 + random.below(8);
            Run {
                text: (0..length).map(|_| random.pick(&characters)).collect(),
                script,
                rtl,
                vertical,
                ligatures: !random.one_in(3),
                language: random.pick(&["en", "de"]),
                weight: random.pick(&[300.0, 400.0, 550.0, 800.0]),
            }
        })
        .collect();
    (tables, varied, vertical, mapped, runs)
}

#[test]
fn random_layout_tables_shape_text_like_harfrust() {
    let mut failures = Vec::new();
    for seed in 1..=1000u64 {
        let (tables, varied, vertical, characters, runs) = random_case(seed);
        let font = font_for(&tables, varied, vertical, &characters);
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

/// A ligature of letters is a letter even if it starts with a mark, also where
/// another ligature skips it. Without `GPOS`, it is not placed like a mark.
#[test]
fn ligatures_that_start_with_a_mark_stay_letters() {
    let charmap = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
    let [a, b, d] = ['a', 'b', 'd'].map(|letter| charmap.map(letter).unwrap().to_u32() as u16);
    let (mark, inner, outer) = (MARKS[0].1, 62, 61);
    let ligature = |first: u16, glyph: u16, last: u16| {
        let mut set = Table::new(&[1]);
        set.link(Table::new(&[glyph, 2, last]).finish());
        substitution(first, set)
    };
    // The second lookup ignores ligatures, so it skips the first ligature.
    let substitutions = layout(vec![
        (4, 0, ligature(mark, inner, b)),
        (4, 4, ligature(a, outer, d)),
    ]);
    let differences = differences(
        &font(&[(b"GSUB", substitutions)], false, true),
        &runs("a\u{301}bd", &[*b"Latn"]),
    );
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// A `GDEF` table in which `glyph` is a mark.
fn definitions_with_mark(glyph: u16) -> Vec<u8> {
    let mut table = Table::new(&[1, 0]);
    table.link(Table::new(&[1, glyph, 1, 3]).finish());
    table.extend(&[0, 0, 0]);
    table.finish()
}

fn runs(text: &str, scripts: &[[u8; 4]]) -> Vec<Run> {
    scripts
        .iter()
        .flat_map(|&script| [false, true].map(|vertical| (script, vertical)))
        .map(|(script, vertical)| Run {
            text: text.to_owned(),
            script,
            // HarfRust reverses the text of these scripts if it runs to the right.
            rtl: matches!(&script, b"Nkoo" | b"Arab" | b"Hebr" | b"Syrc") && !vertical,
            vertical,
            ligatures: true,
            language: "en",
            weight: 400.0,
        })
        .collect()
}

/// Scripts differ in whether marks have a width, and whether marks that the
/// font does not place go by the outlines of the glyphs.
#[test]
fn marks_keep_or_lose_their_width_like_in_harfrust() {
    let scripts = [
        *b"Thai", *b"Deva", *b"Khmr", *b"Mymr", *b"Sinh", *b"Bali", *b"Nkoo", *b"Latn", *b"Hebr",
        *b"Arab", *b"Syrc", *b"Hang",
    ];
    let runs = runs("ba\u{301}\u{308}\u{323}b\u{323}\u{301}", &scripts);
    for tables in [vec![], vec![(b"GDEF", definitions_with_mark(MARKS[0].1))]] {
        let differences = differences(&font(&tables, false, true), &runs);
        assert!(differences.is_empty(), "{}", differences.join("\n"));
    }
}

#[test]
fn letters_keep_their_width_if_a_known_broken_font_calls_them_marks() {
    let charmap = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
    let letter = charmap.map('b').unwrap().to_u32() as u16;
    let mut empty = Table::new(&[1, 0]);
    for _ in 0..3 {
        empty.link(vec![0; 2]);
    }
    let empty = empty.finish();
    // The lengths that the tables of Times New Roman Italic have in Windows 7.
    let tables = [
        (b"GDEF", definitions_with_mark(letter), 442),
        (b"GSUB", empty.clone(), 2874),
        (b"GPOS", empty, 42038),
    ]
    .map(|(tag, mut table, length)| {
        table.resize(length, 0);
        (tag, table)
    });
    let differences = differences(&font(&tables, false, false), &runs("aba", &[*b"Latn"]));
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// A `GSUB` or `GPOS` table that always applies the `lookups`, each with its
/// type, its flags and one subtable.
fn layout(lookups: Vec<(u16, u16, Table)>) -> Vec<u8> {
    let name = [*b"DF", *b"LT"].map(u16::from_be_bytes);
    let count = lookups.len() as u16;
    let mut script = Table::default();
    script.link(Table::new(&[0, 0, 0]).finish());
    script.extend(&[0]);
    let mut scripts = Table::new(&[1, name[0], name[1]]);
    scripts.link(script.finish());
    let mut feature = Table::new(&[0, count]);
    feature.extend(&Vec::from_iter(0..count));
    let mut features = Table::new(&[1, name[0], name[1]]);
    features.link(feature.finish());
    let mut list = Table::new(&[count]);
    for (kind, flags, subtable) in lookups {
        let mut lookup = Table::new(&[kind, flags, 1]);
        lookup.link(subtable.finish());
        list.link(lookup.finish());
    }
    let mut table = Table::new(&[1, 0]);
    for part in [scripts, features, list] {
        table.link(part.finish());
    }
    table.finish()
}

/// A multiple or a ligature substitution of `glyph`, as `target` has it.
fn substitution(glyph: u16, target: Table) -> Table {
    let mut table = Table::new(&[1]);
    table.link(Table::new(&[1, 1, glyph]).finish());
    table.extend(&[1]);
    table.link(target.finish());
    table
}

/// Both halves of the first letter are one component, so that the mark behind
/// them belongs to the first component of the ligature and not to the second.
#[test]
fn glyphs_of_a_multiple_substitution_are_one_component_of_a_ligature() {
    let charmap = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
    let [first, last] = ['a', 'b'].map(|letter| charmap.map(letter).unwrap().to_u32() as u16);
    let (mark, halves, ligature) = (MARKS[0].1, [60, 61], 62);
    let mut ligatures = Table::new(&[1]);
    ligatures.link(Table::new(&[ligature, 3, halves[1], last]).finish());
    let substitutions = layout(vec![
        (
            2,
            0,
            substitution(first, Table::new(&[2, halves[0], halves[1]])),
        ),
        (4, 8, substitution(halves[0], ligatures)),
    ]);

    let anchor = |x: u16| Table::new(&[1, x, 2 * x]).finish();
    let mut marks = Table::new(&[1, 0]);
    marks.link(anchor(50));
    let mut components = Table::new(&[2]);
    components.link(anchor(300));
    components.link(anchor(700));
    let mut carriers = Table::new(&[1]);
    carriers.link(components.finish());
    let mut attachment = Table::new(&[1]);
    attachment.link(Table::new(&[1, 1, mark]).finish());
    attachment.link(Table::new(&[1, 1, ligature]).finish());
    attachment.extend(&[1]);
    attachment.link(marks.finish());
    attachment.link(carriers.finish());

    let tables = [
        (b"GSUB", substitutions),
        (b"GPOS", layout(vec![(5, 0, attachment)])),
    ];
    let differences = differences(&font(&tables, false, true), &runs("a\u{301}b", &[*b"Latn"]));
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
