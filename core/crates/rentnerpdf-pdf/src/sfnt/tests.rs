//! Differential tests: the reader reads fonts as read-fonts 0.41 (the
//! patched fontations revision of the workspace) and skrifa 0.44 do, which
//! it replaces (#269), malformed fonts included.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use skrifa::MetadataProvider;
use skrifa::raw::types::{GlyphId16, Tag as RawTag};
use skrifa::raw::{FontRef as RawFont, TableProvider};

use super::{Attributes, FontRef, PlatformId, Style, Tag, mac_roman_decode, mac_roman_encode};

macro_rules! fonts {
    ($($path:literal),+ $(,)?) => {
        [$(($path, include_bytes!(concat!("../../../../../", $path)).as_slice())),+]
    };
}

/// Every font of the repository: the bundled Noto Sans and the fixtures.
const FONTS: [(&str, &[u8]); 17] = fonts![
    "web/src/fonts/NotoSans-Regular.ttf",
    "web/src/fonts/NotoSans-Bold.ttf",
    "web/src/fonts/NotoSans-Italic.ttf",
    "web/src/fonts/NotoSans-BoldItalic.ttf",
    "fixtures/fonts/NotoColorEmoji-CBDT-Subset.ttf",
    "fixtures/fonts/NotoColorEmoji-COLRv1-Subset.ttf",
    "fixtures/fonts/NotoEmoji-SVG-Subset.ttf",
    "fixtures/fonts/NotoEmoji-sbix-Subset.ttf",
    "fixtures/fonts/NotoNaskhArabic-Regular.ttf",
    "fixtures/fonts/NotoSansCJKjp-Subset.otf",
    "fixtures/fonts/NotoSansCJKsc-Subset.otf",
    "fixtures/fonts/NotoSansDevanagari-Subset.ttf",
    "fixtures/fonts/NotoSansHebrew-Regular.ttf",
    "fixtures/fonts/NotoSansSC-Subset.otf",
    "fixtures/fonts/NotoSansThai-Regular.ttf",
    "fixtures/fonts/OpenSans-Variable-Subset.ttf",
    "fixtures/fonts/malformed/fuzz-name-record.otf",
];

/// The tables the reader reads.
const TABLES: [&[u8; 4]; 8] = [
    b"head", b"hhea", b"hmtx", b"maxp", b"OS/2", b"post", b"name", b"cmap",
];

/// A xorshift generator, seeded so that failures reproduce.
pub(super) struct Random(pub(super) u64);

impl Random {
    pub(super) fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound.max(1) as u64) as usize
    }

    pub(super) fn byte(&mut self) -> u8 {
        // Bias towards the values that bound checks trip over.
        match self.below(4) {
            0 => 0,
            1 => 0xFF,
            _ => self.below(256) as u8,
        }
    }
}

/// The codes compared for each subtable: the Basic Multilingual Plane and
/// the emoji block in full, a sample of the other planes, and the edges.
fn all_codes() -> Vec<u32> {
    let mut codes: Vec<u32> = (0..0x1_0000).chain(0x1_F000..0x2_0000).collect();
    codes.extend((0x1_0000..=0x10_FFFF).step_by(31));
    codes.extend([0x10_FFFF, 0x11_0000, 0xFFFF_FFFF]);
    codes
}

/// A smaller set of codes for the many mutated fonts.
fn sample_codes(random: &mut Random) -> Vec<u32> {
    let mut codes: Vec<u32> = (0..0x300).collect();
    codes.extend((0..1000).map(|_| random.below(0x1_0000) as u32));
    codes.extend((0..100).map(|_| random.below(0x11_0000) as u32));
    codes.extend([0xFFFE, 0xFFFF, 0x1_0000, 0x10_FFFF, 0x11_0000, 0xFFFF_FFFF]);
    codes
}

/// Compares everything the reader reads of every font in `data`.
fn compare(data: &[u8], codes: &[u32], all_glyph_names: bool) {
    for index in 0..3 {
        let raw = RawFont::from_index(data, index);
        let ours = FontRef::from_index(data, index);
        assert_eq!(raw.is_ok(), ours.is_ok(), "font {index}: {:?}", ours.err());
        if let (Ok(raw), Ok(ours)) = (raw, ours) {
            compare_font(&raw, &ours, codes, all_glyph_names);
        }
    }
}

fn compare_font(raw: &RawFont<'_>, ours: &FontRef<'_>, codes: &[u32], all_glyph_names: bool) {
    assert_eq!(raw.ttc_index(), ours.collection_index());
    let raw_tags: Vec<[u8; 4]> = raw
        .table_directory
        .table_records()
        .iter()
        .map(|record| record.tag().to_be_bytes())
        .collect();
    let tags: Vec<[u8; 4]> = ours.table_tags().map(|tag| *tag.get()).collect();
    assert_eq!(raw_tags, tags);
    // A mutated table count can declare thousands of tables: a sample of
    // them is looked up.
    for tag in tags
        .iter()
        .take(64)
        .chain([b"none", b"\0\0\0\0", b"\xFF\xFF\xFF\xFF"])
    {
        assert_eq!(
            raw.table_data(RawTag::new(tag)).map(|data| data.as_bytes()),
            ours.table_data(Tag::new(tag)),
            "table {}",
            String::from_utf8_lossy(tag),
        );
    }

    compare_head(raw, ours);
    compare_hhea(raw, ours);
    compare_hmtx(raw, ours);
    compare_maxp(raw, ours);
    compare_os2(raw, ours);
    compare_post(raw, ours, all_glyph_names);
    compare_name(raw, ours);
    compare_cmap(raw, ours, codes);

    let attributes = Attributes::new(ours);
    let expected = raw.attributes();
    assert_eq!(expected.stretch.ratio(), attributes.stretch);
    assert_eq!(expected.weight.value(), attributes.weight);
    let style = match expected.style {
        skrifa::attribute::Style::Normal => Style::Normal,
        skrifa::attribute::Style::Italic => Style::Italic,
        skrifa::attribute::Style::Oblique(angle) => Style::Oblique(angle),
    };
    assert_eq!(style, attributes.style);
    assert_eq!(raw.glyph_names().num_glyphs(), ours.num_glyphs());
}

fn compare_head(raw: &RawFont<'_>, ours: &FontRef<'_>) {
    let (raw, ours) = (raw.head(), ours.head());
    assert_eq!(raw.is_ok(), ours.is_ok());
    let (Ok(raw), Ok(ours)) = (raw, ours) else {
        return;
    };
    assert_eq!(raw.checksum_adjustment(), ours.checksum_adjustment());
    assert_eq!(raw.units_per_em(), ours.units_per_em());
    assert_eq!(
        [raw.x_min(), raw.y_min(), raw.x_max(), raw.y_max()],
        [ours.x_min(), ours.y_min(), ours.x_max(), ours.y_max()],
    );
    // read-fonts drops the reserved bits, which the reader keeps.
    let known = skrifa::raw::tables::head::MacStyle::all().bits();
    assert_eq!(raw.mac_style().bits(), ours.mac_style() & known);
    assert_eq!(raw.index_to_loc_format(), ours.index_to_loc_format());
}

fn compare_hhea(raw: &RawFont<'_>, ours: &FontRef<'_>) {
    let (raw, ours) = (raw.hhea(), ours.hhea());
    assert_eq!(raw.is_ok(), ours.is_ok());
    let (Ok(raw), Ok(ours)) = (raw, ours) else {
        return;
    };
    assert_eq!(
        [
            raw.ascender().to_i16(),
            raw.descender().to_i16(),
            raw.line_gap().to_i16()
        ],
        [ours.ascender(), ours.descender(), ours.line_gap()],
    );
    assert_eq!(raw.advance_width_max().to_u16(), ours.advance_width_max());
    assert_eq!(
        [raw.caret_slope_rise(), raw.caret_slope_run()],
        [ours.caret_slope_rise(), ours.caret_slope_run()],
    );
    assert_eq!(raw.number_of_h_metrics(), ours.number_of_h_metrics());
}

fn compare_hmtx(raw: &RawFont<'_>, ours: &FontRef<'_>) {
    let (raw, ours) = (raw.hmtx(), ours.hmtx());
    assert_eq!(raw.is_ok(), ours.is_ok());
    let (Ok(raw), Ok(ours)) = (raw, ours) else {
        return;
    };
    let metrics = raw.h_metrics();
    assert_eq!(metrics.len(), ours.long_metric_count());
    for (index, metric) in metrics.iter().enumerate() {
        assert_eq!(Some(metric.advance()), ours.advance(index));
        assert_eq!(Some(metric.side_bearing()), ours.side_bearing(index));
    }
    assert_eq!(ours.advance(metrics.len()), None);
}

fn compare_maxp(raw: &RawFont<'_>, ours: &FontRef<'_>) {
    let (raw, ours) = (raw.maxp(), ours.maxp());
    assert_eq!(raw.is_ok(), ours.is_ok());
    let (Ok(raw), Ok(ours)) = (raw, ours) else {
        return;
    };
    assert_eq!(
        u32::from_be_bytes(raw.version().to_be_bytes()),
        ours.version()
    );
    assert_eq!(raw.num_glyphs(), ours.num_glyphs());
}

fn compare_os2(raw: &RawFont<'_>, ours: &FontRef<'_>) {
    let (raw, ours) = (raw.os2(), ours.os2());
    assert_eq!(raw.is_ok(), ours.is_ok());
    let (Ok(raw), Ok(ours)) = (raw, ours) else {
        return;
    };
    assert_eq!(raw.version(), ours.version());
    assert_eq!(
        [
            raw.us_weight_class(),
            raw.us_width_class(),
            raw.fs_type(),
            raw.fs_selection().bits(),
            raw.us_win_ascent(),
            raw.us_win_descent(),
        ],
        [
            ours.us_weight_class(),
            ours.us_width_class(),
            ours.fs_type(),
            ours.fs_selection() & skrifa::raw::tables::os2::SelectionFlags::all().bits(),
            ours.us_win_ascent(),
            ours.us_win_descent(),
        ],
    );
    assert_eq!(
        [
            raw.x_avg_char_width(),
            raw.y_strikeout_size(),
            raw.y_strikeout_position(),
            raw.s_typo_ascender(),
            raw.s_typo_descender(),
            raw.s_typo_line_gap(),
        ],
        [
            ours.x_avg_char_width(),
            ours.y_strikeout_size(),
            ours.y_strikeout_position(),
            ours.s_typo_ascender(),
            ours.s_typo_descender(),
            ours.s_typo_line_gap(),
        ],
    );
    assert_eq!(raw.sx_height(), ours.sx_height());
    assert_eq!(raw.s_cap_height(), ours.s_cap_height());
}

fn compare_post(raw: &RawFont<'_>, ours: &FontRef<'_>, all_glyph_names: bool) {
    let (raw, ours) = (raw.post(), ours.post());
    assert_eq!(raw.is_ok(), ours.is_ok());
    let (Ok(raw), Ok(ours)) = (raw, ours) else {
        return;
    };
    assert_eq!(
        u32::from_be_bytes(raw.version().to_be_bytes()),
        ours.version()
    );
    assert_eq!(raw.italic_angle().to_bits(), ours.italic_angle());
    assert_eq!(
        [
            raw.underline_position().to_i16(),
            raw.underline_thickness().to_i16()
        ],
        [ours.underline_position(), ours.underline_thickness()],
    );
    assert_eq!(raw.is_fixed_pitch(), ours.is_fixed_pitch());
    assert_eq!(raw.num_names(), ours.num_names());

    let strings: Vec<Option<&str>> = raw
        .string_data()
        .map(|data| {
            data.iter()
                .map(|name| name.ok().map(|name| name.as_str()))
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(strings, ours.strings().collect::<Vec<_>>());

    let indices = raw.glyph_name_index().unwrap_or_default();
    for glyph in 0..indices.len() + 2 {
        assert_eq!(
            indices.get(glyph).map(|index| index.get()),
            ours.glyph_name_index(glyph)
        );
    }
    // `Post::glyph_name` walks the strings for each glyph, so the many
    // mutated fonts compare a sample.
    let glyphs = (0..=u16::MAX).filter(|&glyph| all_glyph_names || !(300..0xFFF0).contains(&glyph));
    for glyph in glyphs {
        assert_eq!(
            raw.glyph_name(GlyphId16::new(glyph)),
            ours.glyph_name(glyph),
            "glyph {glyph}",
        );
    }
}

fn compare_name(raw: &RawFont<'_>, ours: &FontRef<'_>) {
    let (raw_font, our_font) = (raw, ours);
    let (raw, ours) = (raw_font.name(), our_font.name());
    assert_eq!(raw.is_ok(), ours.is_ok());
    let (Ok(raw), Ok(ours)) = (raw, ours) else {
        return;
    };
    let records: Vec<_> = ours.records().collect();
    assert_eq!(raw.name_record().len(), records.len());
    for (expected, record) in raw.name_record().iter().zip(&records) {
        assert_eq!(
            [
                expected.platform_id(),
                expected.encoding_id(),
                expected.language_id(),
                expected.name_id().to_u16(),
            ],
            [
                record.platform_id,
                record.encoding_id,
                record.language_id,
                record.name_id,
            ],
        );
        let string = expected.string(raw.string_data());
        let ours_string = ours.string(record);
        assert_eq!(string.is_ok(), ours_string.is_some());
        if let (Ok(string), Some(ours_string)) = (string, ours_string) {
            assert_eq!(
                string.chars().collect::<String>(),
                ours_string.chars().collect::<String>(),
            );
            assert_eq!(string.to_string(), ours_string.to_string());
        }
    }

    let mut ids: Vec<u16> = records.iter().map(|record| record.name_id).collect();
    ids.extend([0, 6, 0xFFFF]);
    for id in ids {
        let expected: Vec<String> = raw_font
            .localized_strings(skrifa::string::StringId::new(id))
            .map(|string| string.chars().collect())
            .collect();
        let names: Vec<String> = our_font
            .names(id)
            .map(|string| string.chars().collect())
            .collect();
        assert_eq!(expected, names, "name {id}");
    }
}

fn compare_cmap(raw: &RawFont<'_>, ours: &FontRef<'_>, codes: &[u32]) {
    use skrifa::raw::tables::cmap::{CmapSubtable as RawSubtable, PlatformId as RawPlatform};

    let (raw, ours) = (raw.cmap(), ours.cmap());
    assert_eq!(raw.is_ok(), ours.is_ok());
    let (Ok(raw), Ok(ours)) = (raw, ours) else {
        return;
    };
    let platform = |platform: RawPlatform| match platform {
        RawPlatform::Unicode => Some(PlatformId::Unicode),
        RawPlatform::Macintosh => Some(PlatformId::Macintosh),
        RawPlatform::ISO => Some(PlatformId::Iso),
        RawPlatform::Windows => Some(PlatformId::Windows),
        RawPlatform::Custom => Some(PlatformId::Custom),
        _ => None,
    };
    let our_platform = |platform: PlatformId| match platform {
        PlatformId::Unknown(_) => None,
        platform => Some(platform),
    };
    let records: Vec<_> = ours.encoding_records().collect();
    assert_eq!(raw.encoding_records().len(), records.len());
    for (expected, record) in raw.encoding_records().iter().zip(&records) {
        assert_eq!(
            platform(expected.platform_id()),
            our_platform(record.platform_id)
        );
        assert_eq!(expected.encoding_id(), record.encoding_id);
        let subtable = expected
            .subtable(raw.offset_data())
            .ok()
            .filter(|subtable| {
                matches!(
                    subtable,
                    RawSubtable::Format0(_)
                        | RawSubtable::Format4(_)
                        | RawSubtable::Format6(_)
                        | RawSubtable::Format10(_)
                        | RawSubtable::Format12(_)
                        | RawSubtable::Format13(_)
                )
            });
        let ours_subtable = ours.subtable(record).ok();
        assert_eq!(subtable.is_some(), ours_subtable.is_some());
        if let (Some(subtable), Some(ours_subtable)) = (subtable, ours_subtable) {
            assert_eq!(subtable.format(), ours_subtable.format());
            for &code in codes {
                assert_eq!(
                    subtable.map_codepoint(code).map(|glyph| glyph.to_u32()),
                    ours_subtable.map(code).map(|glyph| glyph.to_u32()),
                    "format {} code {code:#x}",
                    ours_subtable.format(),
                );
            }
        }
    }

    let best = raw.best_subtable();
    let ours_best = ours.best_subtable();
    assert_eq!(
        best.as_ref()
            .map(|(index, record, _)| (*index, record.encoding_id())),
        ours_best
            .as_ref()
            .map(|(index, record, _)| (*index, record.encoding_id)),
    );
    if let (Some((_, record, _)), Some((_, ours_record, _))) = (best, ours_best) {
        assert_eq!(record.is_symbol(), ours_record.is_symbol());
        assert_eq!(record.is_mac_roman(), ours_record.is_mac_roman());
    }
}

/// The tables of `data` as (offset, length) in the file, by tag.
pub(super) fn table_ranges(data: &[u8]) -> Vec<([u8; 4], usize, usize)> {
    let count = usize::from(u16::from_be_bytes([data[4], data[5]]));
    (0..count)
        .filter_map(|index| {
            let record = data.get(12 + 16 * index..28 + 16 * index)?;
            let tag = record[..4].try_into().ok()?;
            let offset = u32::from_be_bytes(record[8..12].try_into().ok()?) as usize;
            let length = u32::from_be_bytes(record[12..16].try_into().ok()?) as usize;
            Some((tag, offset, length))
        })
        .collect()
}

/// A collection of `fonts`, whose table offsets count from the file start.
fn collection(fonts: &[&[u8]]) -> Vec<u8> {
    let mut data = b"ttcf\0\x01\0\0".to_vec();
    data.extend(u32::try_from(fonts.len()).unwrap().to_be_bytes());
    let offsets_at = data.len();
    data.resize(offsets_at + 4 * fonts.len(), 0);
    for (index, font) in fonts.iter().enumerate() {
        let base = data.len();
        data[offsets_at + 4 * index..][..4]
            .copy_from_slice(&u32::try_from(base).unwrap().to_be_bytes());
        data.extend_from_slice(font);
        for (table, _) in table_ranges(font).iter().enumerate() {
            let at = base + 12 + 16 * table + 8;
            let offset = u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
            data[at..at + 4]
                .copy_from_slice(&(offset + u32::try_from(base).unwrap()).to_be_bytes());
        }
        data.resize(data.len().next_multiple_of(4), 0);
    }
    data
}

/// A copy of `font` with a few bytes changed where the reader reads: the
/// directory, the headers of the tables, and the `cmap` subtables.
fn mutate(font: &[u8], random: &mut Random) -> Vec<u8> {
    let mut data = font.to_vec();
    if random.below(8) == 0 {
        data.truncate(random.below(data.len()));
        return data;
    }
    let tables: Vec<_> = table_ranges(font)
        .into_iter()
        .filter(|(tag, offset, length)| {
            TABLES.contains(&tag) && offset + length <= font.len() && *length > 0
        })
        .collect();
    let cmap = tables.iter().find(|(tag, ..)| tag == b"cmap").copied();
    for _ in 0..1 + random.below(4) {
        let directory = 12 + 16 * tables.len().max(1);
        let position = match random.below(6) {
            0 => random.below(directory.min(data.len())),
            1 if cmap.is_some() => {
                // The header of a `cmap` subtable.
                let (_, offset, length) = cmap.unwrap();
                let count = usize::from(u16::from_be_bytes([data[offset + 2], data[offset + 3]]));
                let record = offset + 4 + 8 * random.below(count);
                let subtable = data
                    .get(record + 4..record + 8)
                    .map(|bytes| u32::from_be_bytes(bytes.try_into().unwrap()) as usize)
                    .unwrap_or(0);
                offset + (subtable + random.below(24)).min(length - 1)
            }
            2..=3 if !tables.is_empty() => {
                let (_, offset, length) = tables[random.below(tables.len())];
                offset + random.below(length.min(96))
            }
            _ if !tables.is_empty() => {
                let (_, offset, length) = tables[random.below(tables.len())];
                offset + random.below(length)
            }
            _ => random.below(data.len()),
        };
        if let Some(byte) = data.get_mut(position) {
            *byte = random.byte();
        }
    }
    data
}

#[test]
fn fonts_read_as_with_read_fonts() {
    let codes = all_codes();
    for (path, data) in FONTS {
        println!("{path}");
        compare(data, &codes, true);
    }
}

#[test]
fn collections_read_as_with_read_fonts() {
    // The fonts themselves are compared in full by `fonts_read_as_with_read_fonts`.
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let data = collection(&[FONTS[0].1, FONTS[9].1, FONTS[15].1]);
    compare(&data, &sample_codes(&mut random), false);
    for index in 0..4 {
        assert_eq!(
            RawFont::from_index(&data, index).is_ok(),
            FontRef::from_index(&data, index).is_ok()
        );
    }
    let font = FontRef::from_index(&data, 2).unwrap();
    assert_eq!(font.collection_index(), Some(2));
    let units_per_em = FontRef::new(FONTS[15].1)
        .unwrap()
        .head()
        .unwrap()
        .units_per_em();
    assert_eq!(font.head().unwrap().units_per_em(), units_per_em);

    // A single font has only index 0, and other data no font.
    assert!(FontRef::from_index(FONTS[0].1, 1).is_err());
    assert!(FontRef::from_index(b"%PDF-1.7", 0).is_err());
    assert!(FontRef::from_index(&data[..11], 0).is_err());

    for _ in 0..150 {
        let mut mutated = data.clone();
        for _ in 0..1 + random.below(3) {
            let position = random.below(12 + 4 * 3 + 12);
            mutated[position] = random.byte();
        }
        let codes = sample_codes(&mut random);
        compare(&mutated, &codes, false);
    }
}

#[test]
fn mutated_fonts_read_as_with_read_fonts() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    for (path, font) in FONTS {
        for round in 0..60 {
            let data = mutate(font, &mut random);
            let codes = sample_codes(&mut random);
            println!("{path} round {round}");
            compare(&data, &codes, false);
        }
    }
}

/// A font with only a `cmap` table that holds `subtable`.
fn cmap_font(subtable: &[u8], platform: u16, encoding: u16) -> Vec<u8> {
    let mut cmap = vec![0, 0, 0, 1];
    cmap.extend(platform.to_be_bytes());
    cmap.extend(encoding.to_be_bytes());
    cmap.extend(12u32.to_be_bytes());
    cmap.extend_from_slice(subtable);
    let mut data = b"\0\x01\0\0\0\x01\0\x10\0\0\0\0".to_vec();
    data.extend(b"cmap\0\0\0\0");
    data.extend(28u32.to_be_bytes());
    data.extend(u32::try_from(cmap.len()).unwrap().to_be_bytes());
    data.extend(cmap);
    data
}

#[test]
fn random_cmap_subtables_map_as_with_read_fonts() {
    let mut random = Random(0xD1B5_4A32_D192_ED03);
    for _ in 0..3000 {
        let format = [0, 2, 4, 4, 4, 6, 10, 12, 13, 14, 99][random.below(11)];
        let mut subtable = (format as u16).to_be_bytes().to_vec();
        // Small values make segments, groups and ranges that overlap the
        // tested codes, and random lengths cut the arrays short.
        let small = |random: &mut Random, bound: usize| -> [u8; 2] {
            (random.below(bound) as u16).to_be_bytes()
        };
        let length = random.below(120);
        match format {
            4 => {
                subtable.extend([0, 0, 0, 0]);
                subtable.extend(small(&mut random, 24));
                for _ in 0..length / 2 {
                    let value = if random.below(3) == 0 {
                        [random.byte(), random.byte()]
                    } else {
                        small(&mut random, 600)
                    };
                    subtable.extend(value);
                }
            }
            12 | 13 => {
                subtable.extend([0; 10]);
                subtable.extend((random.below(10) as u32).to_be_bytes());
                for _ in 0..length / 4 {
                    subtable.extend((random.below(0x2_0000) as u32).to_be_bytes());
                }
            }
            _ => {
                for _ in 0..length + if format == 0 { random.below(300) } else { 0 } {
                    subtable.push(if random.below(2) == 0 {
                        random.byte()
                    } else {
                        random.below(8) as u8
                    });
                }
            }
        }
        let (platform, encoding) =
            [(3, 0), (3, 1), (3, 10), (0, 3), (1, 0), (0, 6)][random.below(6)];
        let data = cmap_font(&subtable, platform, encoding);
        let codes: Vec<u32> = (0..0x400)
            .chain((0..300).map(|_| random.below(0x2_0000) as u32))
            .chain([0xFFFF, 0x1_0000, 0xF000, 0xF0FF, 0xFFFF_FFFF])
            .collect();
        compare(&data, &codes, false);
    }

    // A subtable offset of 0 points at the `cmap` header, which is no subtable.
    let mut data = cmap_font(&[0; 262], 3, 1);
    data[28 + 8..28 + 12].copy_from_slice(&[0; 4]);
    compare(&data, &all_codes(), false);
    let font = FontRef::new(&data).unwrap();
    assert!(font.cmap().unwrap().best_subtable().is_none());
}

#[test]
fn mac_roman_matches_read_fonts() {
    use skrifa::raw::tables::name::MacRomanMapping;

    for byte in 0..=u8::MAX {
        assert_eq!(MacRomanMapping.decode(byte), mac_roman_decode(byte));
    }
    for char in (0..0x1_1000).filter_map(char::from_u32) {
        assert_eq!(
            MacRomanMapping.encode(char),
            mac_roman_encode(char),
            "{char:?}"
        );
    }
}
