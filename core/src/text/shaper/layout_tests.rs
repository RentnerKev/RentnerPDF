//! Random GSUB, GPOS, GDEF and kern tables shape text like HarfRust.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "the tests build valid font tables"
)]

use super::tests::reference;
use super::*;
use crate::fonts::sfnt::Tag;
use crate::text::fonts::{FontOrigin, FontRegistry, Variation};
use crate::text::style::NumericVariants;

use super::random_tables::{Generator, Random, Table};

const SOURCE: &[u8] = include_bytes!("../../../../fixtures/fonts/OpenSans-Variable-Subset.ttf");
/// The characters of the texts; their glyphs are what the lookups are about.
const LETTERS: [char; 8] = ['a', 'b', 'd', 'e', 'g', 'h', 'n', 'o'];

/// Marks above and below, with glyphs the source uses for something else.
const MARKS: [(char, u16); 3] = [('\u{301}', 44), ('\u{308}', 45), ('\u{323}', 46)];

/// `SOURCE` with other tables for shaping. Its glyphs keep their width in all
/// weights, and those of the marks have none, unless the font is `varied`.
fn font(tables: &[(&[u8; 4], Vec<u8>)], varied: bool) -> Vec<u8> {
    let source = FontRef::new(SOURCE).unwrap();
    let mut kept = vec![
        b"OS/2", b"avar", b"fvar", b"glyf", b"head", b"hhea", b"loca", b"maxp", b"name", b"post",
    ];
    if varied {
        kept.extend([b"HVAR", b"cmap", b"gvar", b"hmtx"]);
    }
    let kept = kept
        .into_iter()
        .map(|tag| (tag, source.table_data(Tag::new(tag)).unwrap().to_vec()));
    let mut all: Vec<_> = kept.chain(tables.iter().cloned()).collect();
    if !varied {
        let mut metrics = source.table_data(Tag::new(b"hmtx")).unwrap().to_vec();
        for (_, glyph) in MARKS {
            metrics[4 * usize::from(glyph)..][..2].fill(0);
        }
        all.push((b"hmtx", metrics));
        let vertical: Vec<_> = (0..source.num_glyphs() as u16)
            .flat_map(|glyph| {
                let mark = MARKS.iter().any(|(_, mark)| *mark == glyph);
                [if mark { 0 } else { 1800 + 3 * glyph }, 200 + glyph]
            })
            .collect();
        let mut header = [0; 18];
        header[0] = 1;
        header[17] = source.num_glyphs() as u16;
        all.push((b"vhea", Table::new(&header).finish()));
        all.push((b"vmtx", Table::new(&vertical).finish()));
        all.push((b"cmap", characters()));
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

/// A `cmap` table for the characters of the texts.
fn characters() -> Vec<u8> {
    let source = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
    let letters = LETTERS.map(|letter| (letter, source.map(letter).unwrap().to_u32() as u16));
    let mut map = Table::new(&[0, 1, 3, 10, 0, 12, 12, 0]).finish();
    let count = (letters.len() + MARKS.len()) as u32;
    for value in [16 + 12 * count, 0, count] {
        map.extend(value.to_be_bytes());
    }
    for (character, glyph) in letters.into_iter().chain(MARKS) {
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

/// Between the masters, HarfRust rounds the distance of two anchors, not each of them.
fn same(actual: &[RawGlyph], expected: &[RawGlyph], interpolated: bool) -> bool {
    let tolerance = if interpolated { 2 } else { 0 };
    let near = |a: i32, b: i32| a.abs_diff(b) <= tolerance;
    actual.len() == expected.len()
        && actual.iter().zip(expected).all(|(a, b)| {
            (a.id, a.cluster) == (b.id, b.cluster)
                && near(a.advance, b.advance)
                && near(a.x_offset, b.x_offset)
                && near(a.y_offset, b.y_offset)
        })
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
            if !same(&actual, &expected, run.weight != 400.0) {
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

#[test]
fn random_layout_tables_shape_text_like_harfrust() {
    let charmap = UnicodeMap::new(SOURCE.to_vec().into(), 0).unwrap();
    let mut glyphs: Vec<_> = LETTERS
        .iter()
        .map(|&letter| charmap.map(letter).unwrap().to_u32() as u16)
        .collect();
    glyphs.extend([60, 61, 62, 100, 101]);
    let mut failures = Vec::new();
    for seed in 1..=400u64 {
        let random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut generator = Generator::new(random, glyphs.clone());
        let kerning = generator.random.one_in(4);
        let varied = kerning || generator.random.one_in(4);
        let mut characters = LETTERS.to_vec();
        if !varied {
            characters.extend(MARKS.map(|(mark, _)| mark));
            generator.marks = MARKS.map(|(_, glyph)| glyph).to_vec();
        }
        let mut tables = Vec::new();
        if !generator.random.one_in(5) {
            tables.push((b"GDEF", generator.definitions()));
        }
        if !generator.random.one_in(5) {
            generator.multiplied = generator.random.one_in(2);
            tables.push((b"GSUB", generator.layout(false)));
        }
        if kerning {
            tables.push((b"kern", generator.kerning()));
        } else {
            tables.push((b"GPOS", generator.layout(true)));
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
                    // The outlines' variations do not move the vertical origin yet.
                    weight: if vertical && varied {
                        400.0
                    } else {
                        random.pick(&[300.0, 400.0, 550.0, 800.0])
                    },
                }
            })
            .collect();
        for difference in differences(&font(&tables, varied), &runs) {
            failures.push(format!("seed {seed}, {difference}"));
        }
    }
    failures.sort_by_key(String::len);
    for failure in failures.iter().take(24) {
        eprintln!("{failure}");
    }
    assert!(failures.is_empty(), "{} runs differ", failures.len());
}
