//! Random composites come out as with `skrifa`, and damaged ones without a panic.

#![allow(
    clippy::unwrap_used,
    reason = "the test constructs valid SFNT table fixtures"
)]

use super::super::tests::Random;
use super::tests::{Trace, font_with_table};
use super::*;
use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlineGlyphFormat};

/// Variable fonts with their axes and glyphs: `glyf` and `CFF2` outlines.
const FONTS: [(&[u8], usize, usize); 2] = [
    (
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../fixtures/fonts/OpenSans-Variable-Subset.ttf"
        )),
        2,
        129,
    ),
    (
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../fixtures/fonts/fontations/cantarell_vf_trimmed.ttf"
        )),
        1,
        6,
    ),
];

/// The composites are the glyphs from 1 on.
const COMPOSITES: usize = 4;
const CONDITIONS: usize = 8;
const REGIONS: usize = 5;
/// Delta sets for each tuple length; the tuples of length `n` are in subtable `n - 1`.
const DELTA_SETS: usize = 2;
const AXIS_LISTS: usize = 4;

fn push(data: &mut Vec<u8>, values: &[i16]) {
    data.extend(values.iter().flat_map(|value| value.to_be_bytes()));
}

fn push_uint24(data: &mut Vec<u8>, value: usize) {
    data.extend(&(value as u32).to_be_bytes()[1..]);
}

/// A variable-length integer, sometimes with more bytes than it needs.
fn push_uint32var(data: &mut Vec<u8>, value: u32, random: &mut Random) {
    let needed = match value {
        0..0x80 => 0,
        0x80..0x4000 => 1,
        0x4000..0x20_0000 => 2,
        0x20_0000..0x1000_0000 => 3,
        _ => 4,
    };
    let following = (needed + random.below(2)).min(4);
    let bytes = value.to_be_bytes();
    if following == 4 {
        data.push(0xF0);
        data.extend(bytes);
    } else {
        data.push(!(0xFF >> following) | bytes[3 - following]);
        data.extend(&bytes[4 - following..]);
    }
}

/// Values in runs of bytes, words, longs or zeros.
fn push_packed(data: &mut Vec<u8>, values: &[i32], random: &mut Random) {
    let mut rest = values;
    while !rest.is_empty() {
        let (run, tail) = rest.split_at(1 + random.below(rest.len()));
        rest = tail;
        let length = run.len() as u8 - 1;
        if run.iter().all(|&value| value == 0) {
            data.push(0x80 | length);
        } else if run.iter().all(|&value| i8::try_from(value).is_ok()) && random.below(2) == 0 {
            data.push(length);
            data.extend(run.iter().map(|&value| value as u8));
        } else if random.below(2) == 0 {
            data.push(0x40 | length);
            data.extend(run.iter().flat_map(|&value| (value as i16).to_be_bytes()));
        } else {
            data.push(0xC0 | length);
            data.extend(run.iter().flat_map(|value| value.to_be_bytes()));
        }
    }
}

fn index(items: &[Vec<u8>], random: &mut Random) -> Vec<u8> {
    let mut data = (items.len() as u32).to_be_bytes().to_vec();
    let size = 2 + random.below(3);
    data.push(size as u8);
    let mut end = 1u32;
    data.extend(&end.to_be_bytes()[4 - size..]);
    for item in items {
        end += item.len() as u32;
        data.extend(&end.to_be_bytes()[4 - size..]);
    }
    data.extend(items.iter().flatten());
    data
}

fn between(random: &mut Random, low: i32, high: i32) -> i32 {
    low + random.below((high - low + 1) as usize) as i32
}

fn variation_index(length: usize, random: &mut Random) -> u32 {
    if random.below(8) == 0 {
        return u32::MAX;
    }
    ((length as u32 - 1) << 16) | random.below(DELTA_SETS) as u32
}

fn condition(axes: usize, depth: usize, random: &mut Random) -> Vec<u8> {
    let mut data = Vec::new();
    match random.below(if depth == 0 { 2 } else { 5 }) {
        0 => {
            let low = between(random, -16384, 8192);
            let range = [low as i16, between(random, low, 16384) as i16];
            push(&mut data, &[1, random.below(axes + 1) as i16]);
            push(&mut data, &range);
        }
        1 => {
            push(&mut data, &[2, between(random, -50, 50) as i16]);
            data.extend(variation_index(1, random).to_be_bytes());
        }
        kind @ (2 | 3) => {
            push(&mut data, &[kind as i16 + 1]);
            let children: Vec<_> = (0..random.below(4))
                .map(|_| condition(axes, depth - 1, random))
                .collect();
            data.push(children.len() as u8);
            let mut offset = 3 + 3 * children.len();
            for child in &children {
                push_uint24(&mut data, offset);
                offset += child.len();
            }
            data.extend(children.iter().flatten());
        }
        _ => {
            push(&mut data, &[5]);
            push_uint24(&mut data, 5);
            data.extend(condition(axes, depth - 1, random));
        }
    }
    data
}

/// A list of tables behind a count and their offsets.
fn table_list(count: &[u8], header: usize, tables: &[Vec<u8>]) -> Vec<u8> {
    let mut data = count.to_vec();
    let mut offset = header + count.len() + 4 * tables.len();
    for table in tables {
        data.extend((offset as u32).to_be_bytes());
        offset += table.len();
    }
    data.extend(tables.iter().flatten());
    data
}

fn variation_store(axes: usize, random: &mut Random) -> Vec<u8> {
    let regions: Vec<_> = (0..REGIONS)
        .map(|_| {
            let count = random.below(axes + 1);
            let mut region = (count as u16).to_be_bytes().to_vec();
            for axis in 0..count {
                let peak = between(random, -2, 2) * 8192;
                // Ranges across zero apply everywhere, which `skrifa` ignores at zero: left out.
                let (start, end) = if peak < 0 {
                    (between(random, -16384, peak), between(random, peak, 0))
                } else {
                    (between(random, 0, peak), between(random, peak, 16384))
                };
                push(&mut region, &[axis as i16, start as i16, peak as i16]);
                push(&mut region, &[end as i16]);
            }
            region
        })
        .collect();
    let region_list = table_list(&(REGIONS as u16).to_be_bytes(), 0, &regions);
    let subtables: Vec<_> = (1..=TRANSFORM_BITS.len())
        .map(|length| {
            let mut data = vec![1];
            let count = random.below(4);
            push(&mut data, &[count as i16]);
            for _ in 0..count {
                push(&mut data, &[random.below(REGIONS) as i16]);
            }
            let sets: Vec<_> = (0..DELTA_SETS)
                .map(|_| {
                    let deltas: Vec<_> = (0..count * length)
                        .map(|_| between(random, -300, 300) * between(random, 0, 1))
                        .collect();
                    let mut packed = Vec::new();
                    push_packed(&mut packed, &deltas, random);
                    packed
                })
                .collect();
            data.extend(index(&sets, random));
            data
        })
        .collect();
    let mut data = 1u16.to_be_bytes().to_vec();
    let body = table_list(&(subtables.len() as u16).to_be_bytes(), 6, &subtables);
    data.extend(((6 + body.len()) as u32).to_be_bytes());
    data.extend(body);
    data.extend(region_list);
    data
}

fn component(own: usize, axis_lists: &[Vec<i32>], glyphs: usize, random: &mut Random) -> Vec<u8> {
    let mut flags = random.below(1 << 15) as u32;
    let extra = random.below(8) == 0;
    if extra {
        flags |= 1 << 20 | 1 << 17;
    }
    let mut data = Vec::new();
    push_uint32var(&mut data, flags, random);
    // Composites below this one, the base outline of this one, or simple glyphs.
    let glyph = match random.below(4) {
        0 | 1 if own > 1 => 1 + random.below(own - 1),
        2 => own,
        _ => COMPOSITES + 1 + random.below(glyphs - COMPOSITES - 1),
    };
    if flags & WIDE_GLYPH == 0 {
        push(&mut data, &[glyph as i16]);
    } else {
        push_uint24(&mut data, glyph);
    }
    if flags & HAVE_CONDITION != 0 {
        push_uint32var(&mut data, random.below(CONDITIONS) as u32, random);
    }
    let mut axes = 0;
    if flags & HAVE_AXES != 0 {
        let list = random.below(AXIS_LISTS);
        axes = axis_lists[list].len();
        push_uint32var(&mut data, list as u32, random);
        let values: Vec<_> = (0..axes).map(|_| between(random, -2, 2) * 8000).collect();
        push_packed(&mut data, &values, random);
    }
    if flags & VARY_AXES != 0 {
        push_uint32var(&mut data, variation_index(axes.max(1), random), random);
    }
    let fields = TRANSFORM_BITS.iter().filter(|&&bit| flags & bit != 0);
    if flags & VARY_TRANSFORM != 0 {
        let count = fields.clone().count().max(1);
        push_uint32var(&mut data, variation_index(count, random), random);
    }
    for &bit in fields {
        let value = match bit {
            // Scales from 0.5 to 1.5 and angles up to 45 degrees.
            0x100 | 0x200 => between(random, 512, 1536),
            0x40 | 0x2000 | 0x4000 => between(random, -1024, 1024),
            _ => between(random, -500, 500),
        };
        push(&mut data, &[value as i16]);
    }
    if extra {
        // Fields of flags without a meaning are skipped.
        push_uint32var(&mut data, 70_000, random);
        push_uint32var(&mut data, 3, random);
    }
    data
}

fn varc_table(axes: usize, glyphs: usize, random: &mut Random) -> Vec<u8> {
    let mut coverage = Vec::new();
    push(&mut coverage, &[1, COMPOSITES as i16]);
    for glyph in 1..=COMPOSITES {
        push(&mut coverage, &[glyph as i16]);
    }
    let conditions: Vec<_> = (0..CONDITIONS)
        .map(|_| condition(axes, 3, random))
        .collect();
    let axis_lists: Vec<Vec<i32>> = (0..AXIS_LISTS)
        .map(|_| {
            let first = random.below(axes) as i32;
            let both = axes == 2 && random.below(2) == 0;
            if both {
                vec![first, 1 - first]
            } else {
                vec![first]
            }
        })
        .collect();
    let packed_lists: Vec<_> = axis_lists
        .iter()
        .map(|list| {
            let mut data = Vec::new();
            push_packed(&mut data, list, random);
            data
        })
        .collect();
    let records: Vec<_> = (1..=COMPOSITES)
        .map(|own| {
            (0..1 + random.below(3))
                .flat_map(|_| component(own, &axis_lists, glyphs, random))
                .collect()
        })
        .collect();
    let tables = [
        coverage,
        variation_store(axes, random),
        table_list(&(CONDITIONS as u32).to_be_bytes(), 0, &conditions),
        index(&packed_lists, random),
        index(&records, random),
    ];
    table_list(&0x0001_0000u32.to_be_bytes(), 0, &tables)
}

fn location(axes: usize, random: &mut Random) -> Vec<F2Dot14> {
    (0..axes)
        .map(|_| F2Dot14::from_bits((between(random, -4, 4) * 4096) as i16))
        .collect()
}

fn assert_same(actual: &Trace, expected: &Trace, context: &str) {
    let kinds = |trace: &Trace| trace.0.iter().map(|(kind, _)| *kind).collect::<Vec<_>>();
    assert_eq!(kinds(actual), kinds(expected), "{context}");
    for ((_, ours), (_, theirs)) in actual.0.iter().zip(&expected.0) {
        for (a, b) in ours.iter().zip(theirs) {
            let tolerance = 0.02 + b.abs() * 1e-4;
            assert!((a - b).abs() <= tolerance, "{context}: {ours:?} {theirs:?}");
        }
    }
}

#[test]
fn random_composites_are_drawn_like_with_skrifa() {
    let mut random = Random(0x5EED_0001);
    let mut drawn = 0;
    for round in 0..300 {
        let (source, axes, glyphs) = FONTS[round % FONTS.len()];
        let bytes = font_with_table(source, *b"VARC", &varc_table(axes, glyphs, &mut random));
        let font = FontRef::new(&bytes).unwrap();
        let ours = font.varc_outlines().unwrap();
        let reference = skrifa::FontRef::new(&bytes).unwrap().outline_glyphs();
        assert_eq!(reference.format(), Some(OutlineGlyphFormat::Varc));
        for glyph in 1..=COMPOSITES as u32 {
            let coords = location(axes, &mut random);
            let theirs: Vec<_> = coords
                .iter()
                .map(|coord| NormalizedCoord::from_bits(coord.to_bits()))
                .collect();
            for size in [None, Some(24.0), Some(1000.0)] {
                let context = format!("round {round}, glyph {glyph}, {size:?}, {coords:?}");
                let mut actual = Trace::default();
                let outline = ours.get(GlyphId::new(glyph)).unwrap();
                let result = outline.draw(&Location::new(coords.clone()), size, &mut actual);
                assert!(result.is_ok(), "{context}: {result:?}");
                let mut expected = Trace::default();
                let size = size.map_or_else(Size::unscaled, Size::new);
                let settings = DrawSettings::unhinted(size, LocationRef::new(&theirs));
                let outline = reference.get(skrifa::GlyphId::new(glyph)).unwrap();
                outline.draw(settings, &mut expected).unwrap();
                assert_same(&actual, &expected, &context);
                drawn += usize::from(!actual.0.is_empty());
            }
        }
    }
    // Conditions hide some of the components, but not most of them.
    assert!(drawn > 1500, "{drawn}");
}

#[test]
fn damaged_composites_end_with_an_error_or_an_outline() {
    let mut random = Random(0xDA3A_0002);
    let mut errors = 0;
    for round in 0..1500 {
        let (source, axes, glyphs) = FONTS[round % FONTS.len()];
        let mut table = varc_table(axes, glyphs, &mut random);
        for _ in 0..1 + random.below(3) {
            let at = random.below(table.len());
            table[at] = random.byte();
        }
        if random.below(4) == 0 {
            table.truncate(random.below(table.len()));
        }
        let bytes = font_with_table(source, *b"VARC", &table);
        let font = FontRef::new(&bytes).unwrap();
        let Some(outlines) = font.varc_outlines() else {
            errors += 1;
            continue;
        };
        for glyph in 0..=COMPOSITES as u32 {
            if let Some(outline) = outlines.get(GlyphId::new(glyph)) {
                let location = Location::new(location(axes, &mut random));
                if let Err(error) = outline.draw(&location, Some(16.0), &mut Trace::default()) {
                    assert!(!error.to_string().is_empty());
                    errors += 1;
                }
            }
        }
    }
    assert!(errors > 100, "{errors}");
}

#[test]
fn composites_that_nest_too_deeply_or_draw_too_much_are_refused() {
    let simple = |components: &[(usize, usize)]| {
        // Glyph `n` has components without a transform.
        let count = components.len();
        let mut coverage = Vec::new();
        push(&mut coverage, &[1, count as i16]);
        for glyph in 1..=count {
            push(&mut coverage, &[glyph as i16]);
        }
        let records: Vec<_> = components
            .iter()
            .map(|&(child, repeated)| [0, 0, child as u8].repeat(repeated))
            .collect();
        let records = index(&records, &mut Random(1));
        let mut table = 0x0001_0000u32.to_be_bytes().to_vec();
        for offset in [24, 0, 0, 0, 24 + coverage.len()] {
            table.extend((offset as u32).to_be_bytes());
        }
        table.extend(coverage);
        table.extend(records);
        font_with_table(FONTS[0].0, *b"VARC", &table)
    };
    let draw = |bytes: &[u8]| {
        let outlines = FontRef::new(bytes).unwrap().varc_outlines().unwrap();
        let outline = outlines.get(GlyphId::new(1)).unwrap();
        outline.draw(&Location::default(), None, &mut Trace::default())
    };
    let chain = |length: usize| (2..=length + 1).map(|glyph| (glyph, 1)).collect::<Vec<_>>();
    assert!(draw(&simple(&chain(MAX_DEPTH))).is_ok());
    let result = draw(&simple(&chain(MAX_DEPTH + 1)));
    assert!(matches!(result, Err(VarcError::Limit)), "{result:?}");
    // Every level draws the next one 16 times.
    let wide: Vec<_> = (2..=8).map(|glyph| (glyph, 16)).collect();
    let result = draw(&simple(&wide));
    assert!(matches!(result, Err(VarcError::Limit)), "{result:?}");
    let result = draw(&simple(&[(255, 1)]));
    assert!(matches!(result, Err(VarcError::MissingGlyph)), "{result:?}");
}
