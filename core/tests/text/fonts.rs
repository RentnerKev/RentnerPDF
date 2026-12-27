use rentnerpdf::ir::FontSynthesis;
use rentnerpdf::text::{FontStyle, Hyphens, Paragraph, ParagraphStyle, TextIndent};
use rentnerpdf::{Engine, EngineOptions, ErrorCode};

use crate::common::{
    corpus, corpus_engine, engine, engine_with, fixture, noto_sans, noto_sans_family,
};

/// Registration index of the font each cluster uses, in logical order.
fn cluster_fonts(paragraph: &Paragraph) -> Vec<usize> {
    paragraph
        .clusters()
        .iter()
        .map(|cluster| paragraph.runs()[cluster.run()].font().index())
        .collect()
}

fn font_of(engine: &Engine, style: &ParagraphStyle) -> usize {
    let paragraph = engine.layout_paragraph("Hamburg", style).expect("layout");
    paragraph.runs()[0].font().index()
}

fn styled(family: &[&str], weight: u16, font_style: FontStyle) -> ParagraphStyle {
    ParagraphStyle {
        font_family: family.iter().map(|name| (*name).to_owned()).collect(),
        font_weight: weight,
        font_style,
        ..ParagraphStyle::default()
    }
}

#[test]
fn faces_report_family_weight_and_style_from_the_font() {
    let engine = engine_with(noto_sans_family(), Vec::new());
    let faces = engine.faces();
    let faces: Vec<(&str, u16, FontStyle)> = faces
        .iter()
        .map(|face| (face.family(), face.weight(), face.style()))
        .collect();
    assert_eq!(
        faces,
        [
            ("Noto Sans", 400, FontStyle::Normal),
            ("Noto Sans", 700, FontStyle::Normal),
            ("Noto Sans", 400, FontStyle::Italic),
            ("Noto Sans", 700, FontStyle::Italic),
        ]
    );
}

#[test]
fn css_font_matching_selects_weight_and_slant() {
    // Registered as Regular 0, Bold 1, Italic 2, Bold Italic 3.
    let engine = engine_with(noto_sans_family(), Vec::new());
    for (weight, style, expected) in [
        (400, FontStyle::Normal, 0),
        (700, FontStyle::Normal, 1),
        // 400–500 prefers up to 500, then lighter.
        (500, FontStyle::Normal, 0),
        // Above 500 prefers heavier, then lighter.
        (600, FontStyle::Normal, 1),
        (900, FontStyle::Normal, 1),
        // Below 400 prefers lighter, then heavier.
        (100, FontStyle::Normal, 0),
        (400, FontStyle::Italic, 2),
        (700, FontStyle::Italic, 3),
        // Oblique falls back to italic.
        (700, FontStyle::Oblique, 3),
    ] {
        let style = styled(&["Noto Sans"], weight, style);
        assert_eq!(font_of(&engine, &style), expected, "{weight} {style:?}");
    }
}

#[test]
fn synthetic_faces_keep_the_matched_faces_and_line_metrics() {
    let mut fonts = noto_sans_family();
    fonts.push(fixture("fonts/NotoSansHebrew-Regular.ttf"));
    let engine = engine_with(fonts, Vec::new());
    let mut style = styled(&["Noto Sans"], 700, FontStyle::Italic);
    style.max_width = 100.0;
    let text = "Hamburg שלום Hamburg שלום";
    let regular = engine.layout_paragraph(text, &style).expect("layout");
    style.font_synthesis = FontSynthesis::WeightStyle;
    let synthetic = engine.layout_paragraph(text, &style).expect("layout");

    let fonts = cluster_fonts(&synthetic);
    assert_eq!(
        fonts.first(),
        Some(&3),
        "Latin in real Noto Sans Bold Italic"
    );
    assert_eq!(
        fonts.last(),
        Some(&4),
        "Hebrew in the available fallback face"
    );
    assert_eq!(fonts, cluster_fonts(&regular));
    assert_eq!(synthetic.glyphs(), regular.glyphs());
    assert!(regular.lines().len() > 1, "the paragraph wraps");
    assert_eq!(synthetic.lines(), regular.lines());
}

#[test]
fn family_names_match_case_insensitively_and_unknown_names_fall_back() {
    let engine = engine_with(
        vec![fixture("fonts/NotoSansHebrew-Regular.ttf")],
        noto_sans_family(),
    );
    // Faces: Hebrew 0 (user, default family), Noto Sans 1–4 (default fonts).
    assert_eq!(
        font_of(&engine, &styled(&["NOTO sans"], 700, FontStyle::Normal)),
        2
    );
    assert_eq!(
        font_of(
            &engine,
            &styled(&["Inter", "noto sans"], 400, FontStyle::Italic)
        ),
        3
    );
    // Unknown and generic families select the default family; the Hebrew font
    // has no Latin letters, so they fall back to Noto Sans in the same style.
    let unknown = styled(&["Inter", "sans-serif"], 700, FontStyle::Normal);
    let paragraph = engine
        .layout_paragraph("Hamburg שלום", &unknown)
        .expect("layout");
    let fonts = cluster_fonts(&paragraph);
    assert_eq!(fonts.first(), Some(&2), "Latin in Noto Sans Bold");
    assert_eq!(fonts.last(), Some(&0), "Hebrew in the default family");
}

#[test]
fn user_fonts_replace_default_fonts_of_the_same_family() {
    // The user's Regular defines "Noto Sans"; the bundled Bold is not used.
    let engine = engine_with(
        vec![noto_sans("NotoSans-Regular.ttf")],
        vec![noto_sans("NotoSans-Bold.ttf")],
    );
    let bold = styled(&["Noto Sans"], 700, FontStyle::Normal);
    assert_eq!(font_of(&engine, &bold), 0);
    assert_eq!(
        font_of(
            &engine,
            &ParagraphStyle {
                font_weight: 700,
                ..ParagraphStyle::default()
            }
        ),
        0
    );
}

#[test]
fn files_of_one_family_share_its_characters() {
    // Two files of one face, as web fonts split it: a to z and, with an m
    // of its own, Latin Extended-A.
    let latin = || noto_sans_with_table(b"cmap", &format_12_cmap(&[[0x61, 0x7a, 68]]));
    let extended = || {
        let groups = [[0x6d, 0x6d, 80], [0x100, 0x17f, 200]];
        noto_sans_with_table(b"cmap", &format_12_cmap(&groups))
    };
    let style = styled(&["Noto Sans"], 400, FontStyle::Normal);
    let fonts = |engine: &Engine, style: &ParagraphStyle| {
        cluster_fonts(&engine.layout_paragraph("možno", style).expect("layout"))
    };
    let engine = engine_with(vec![latin(), extended()], Vec::new());
    assert_eq!(fonts(&engine, &style), [0, 0, 1, 0, 0]);
    // The file that is registered first serves what both have.
    let engine = engine_with(vec![extended(), latin()], Vec::new());
    assert_eq!(fonts(&engine, &style), [0, 1, 0, 1, 1]);

    // Files of another weight do not mix in.
    let bold = noto_sans("NotoSans-Bold.ttf");
    let engine = engine_with(vec![latin(), bold, extended()], Vec::new());
    assert_eq!(fonts(&engine, &style), [0, 0, 2, 0, 0]);
    let bold = styled(&["Noto Sans"], 700, FontStyle::Normal);
    assert_eq!(fonts(&engine, &bold), [1; 5]);
}

#[test]
fn default_fonts_serve_when_no_user_font_is_registered() {
    let engine = engine_with(Vec::new(), noto_sans_family());
    assert_eq!(font_of(&engine, &ParagraphStyle::default()), 0);
    assert_eq!(font_of(&engine, &styled(&[], 700, FontStyle::Italic)), 3);
    let pdf = engine
        .render(&fixture("ir/hello.json"))
        .expect("render with default fonts");
    assert!(pdf.starts_with(b"%PDF-"));
}

#[test]
fn each_grapheme_takes_the_first_font_that_covers_it() {
    let corpus = corpus();
    let engine = corpus_engine(&corpus);
    // Corpus fonts: Noto Sans 0, Noto Naskh Arabic 1, Noto Sans Hebrew 2.
    let text = "Hallo مرحبا שלום!";
    let paragraph = engine
        .layout_paragraph(text, &ParagraphStyle::default())
        .expect("layout");
    let fonts = cluster_fonts(&paragraph);
    let font_at = |needle: &str| {
        let offset = text.find(needle).expect("needle");
        let index = paragraph
            .clusters()
            .iter()
            .position(|cluster| cluster.text().start == offset)
            .expect("cluster");
        fonts[index]
    };
    assert_eq!(font_at("H"), 0);
    assert_eq!(font_at("م"), 1);
    assert_eq!(font_at("ש"), 2);
    assert_eq!(font_at("!"), 0);
    assert!(
        paragraph.glyphs().iter().all(|glyph| glyph.id() != 0),
        "no .notdef"
    );
}

#[test]
fn uncovered_text_uses_the_primary_font_with_notdef() {
    let paragraph = engine()
        .layout_paragraph("日本", &ParagraphStyle::default())
        .expect("layout");
    assert_eq!(cluster_fonts(&paragraph), [0, 0]);
    assert!(paragraph.glyphs().iter().all(|glyph| glyph.id() == 0));
}

#[test]
fn text_needs_a_font_and_a_valid_style() {
    let without_fonts = Engine::new(EngineOptions::default()).expect("engine");
    let error = without_fonts
        .layout_paragraph("Hallo", &ParagraphStyle::default())
        .expect_err("no font");
    assert_eq!(error.code(), ErrorCode::FontNotFound);

    for style in [
        ParagraphStyle {
            font_size: 0.0,
            ..ParagraphStyle::default()
        },
        ParagraphStyle {
            font_size: f32::NAN,
            ..ParagraphStyle::default()
        },
        ParagraphStyle {
            font_weight: 0,
            ..ParagraphStyle::default()
        },
        ParagraphStyle {
            max_width: -1.0,
            ..ParagraphStyle::default()
        },
        ParagraphStyle {
            text_indent: TextIndent {
                points: f32::NAN,
                percent: 0.0,
            },
            ..ParagraphStyle::default()
        },
        ParagraphStyle {
            text_indent: TextIndent {
                points: 0.0,
                percent: f32::INFINITY,
            },
            ..ParagraphStyle::default()
        },
    ] {
        let error = engine()
            .layout_paragraph("Hallo", &style)
            .expect_err("invalid style");
        assert_eq!(error.code(), ErrorCode::InvalidDocument, "{style:?}");
    }
}

/// Noto Sans Regular with its cmap replaced by one format 12 subtable that
/// maps `A` to `Z` to glyph 70,000, beyond OpenType's 16-bit glyph ids.
fn font_with_wide_glyph_ids() -> Vec<u8> {
    noto_sans_with_table(b"cmap", &format_12_cmap(&[[0x41, 0x5A, 70_000]]))
}

/// A cmap with one format 12 subtable of `groups` (first and last
/// character, first glyph).
fn format_12_cmap(groups: &[[u32; 3]]) -> Vec<u8> {
    let mut cmap = Vec::new();
    for value in [0_u16, 1, 3, 10] {
        cmap.extend(value.to_be_bytes());
    }
    cmap.extend(12_u32.to_be_bytes());
    cmap.extend(12_u16.to_be_bytes());
    cmap.extend(0_u16.to_be_bytes());
    let count = u32::try_from(groups.len()).expect("group count");
    for value in [16 + 12 * count, 0, count] {
        cmap.extend(value.to_be_bytes());
    }
    for value in groups.iter().flatten() {
        cmap.extend(value.to_be_bytes());
    }
    cmap
}

/// Noto Sans Regular with one table replaced.
fn noto_sans_with_table(replaced: &[u8; 4], replacement: &[u8]) -> Vec<u8> {
    with_table(&noto_sans("NotoSans-Regular.ttf"), replaced, replacement)
}

/// `font` that maps only the characters from `first` to `last`, like one of
/// the files of a split web font. The glyphs are any.
pub fn font_for(font: &[u8], first: char, last: char) -> Vec<u8> {
    let cmap = format_12_cmap(&[[first.into(), last.into(), 1]]);
    with_table(font, b"cmap", &cmap)
}

pub fn noto_sans_for(first: char, last: char) -> Vec<u8> {
    font_for(&noto_sans("NotoSans-Regular.ttf"), first, last)
}

/// `font` with one table replaced; the tables are laid out anew
/// (checksums 0).
fn with_table(font: &[u8], replaced: &[u8; 4], replacement: &[u8]) -> Vec<u8> {
    let read_u32 = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().expect("4 bytes"));
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let tables: Vec<([u8; 4], Vec<u8>)> = (0..count)
        .map(|index| {
            let record = 12 + index * 16;
            let tag: [u8; 4] = font[record..record + 4].try_into().expect("tag");
            let offset = read_u32(record + 8) as usize;
            let length = read_u32(record + 12) as usize;
            let data = if &tag == replaced {
                replacement.to_vec()
            } else {
                font[offset..offset + length].to_vec()
            };
            (tag, data)
        })
        .collect();
    let header = 12 + tables.len() * 16;
    let mut directory = font[..12].to_vec();
    let mut body = Vec::new();
    for (tag, data) in &tables {
        let offset = u32::try_from(header + body.len()).expect("offset");
        let length = u32::try_from(data.len()).expect("length");
        directory.extend(tag);
        directory.extend(0_u32.to_be_bytes());
        directory.extend(offset.to_be_bytes());
        directory.extend(length.to_be_bytes());
        body.extend(data);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    directory.extend(body);
    directory
}

/// Noto Sans Regular whose simple glyphs claim no contours but keep point
/// data after an empty instruction block, starting with a flag byte
/// without the repeat bit.
fn font_with_contourless_glyphs() -> Vec<u8> {
    let mut font = noto_sans("NotoSans-Regular.ttf");
    let read_u16 =
        |font: &[u8], at: usize| usize::from(u16::from_be_bytes([font[at], font[at + 1]]));
    let read_u32 = |font: &[u8], at: usize| {
        u32::from_be_bytes(font[at..at + 4].try_into().expect("4 bytes")) as usize
    };
    let table = |font: &[u8], wanted: &[u8; 4]| {
        (0..read_u16(font, 4))
            .map(|index| 12 + index * 16)
            .find(|&record| &font[record..record + 4] == wanted)
            .map(|record| read_u32(font, record + 8))
            .expect("table")
    };
    let (head, maxp, loca, glyf) = (
        table(&font, b"head"),
        table(&font, b"maxp"),
        table(&font, b"loca"),
        table(&font, b"glyf"),
    );
    let long = read_u16(&font, head + 50) == 1;
    let offset = |font: &[u8], index: usize| {
        if long {
            read_u32(font, loca + index * 4)
        } else {
            read_u16(font, loca + index * 2) * 2
        }
    };
    for glyph in 0..read_u16(&font, maxp + 4) {
        let (start, end) = (offset(&font, glyph), offset(&font, glyph + 1));
        let record = glyf + start;
        if end - start > 13 && read_u16(&font, record) < 0x8000 {
            font[record..record + 2].copy_from_slice(&[0, 0]);
            font[record + 10..record + 12].copy_from_slice(&[0, 0]);
            font[record + 12] = 0x01;
        }
    }
    font
}

#[test]
fn fonts_with_contourless_glyphs_that_carry_points_are_refused() {
    // Found by the `font` fuzz target (Phase 7c): the PDF writer's font parser
    // (read-fonts 0.41) indexed past an empty buffer for such a glyph while
    // writing the PDF.
    let error = Engine::new(EngineOptions {
        fonts: vec![font_with_contourless_glyphs()],
        ..EngineOptions::default()
    })
    .err()
    .expect("the font is refused");
    assert_eq!(error.code(), ErrorCode::UnsupportedFont, "{error}");
    assert!(error.message().contains("no contours"), "{error}");
}

#[test]
fn fonts_without_units_per_em_are_refused() {
    // Found by the `font` fuzz target (Phase 7c): the PDF writer divided by the
    // units per em for the font descriptor.
    let mut font = noto_sans("NotoSans-Regular.ttf");
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let head = (0..count)
        .map(|index| 12 + index * 16)
        .find(|&record| &font[record..record + 4] == b"head")
        .map(|record| {
            u32::from_be_bytes(font[record + 8..record + 12].try_into().expect("offset")) as usize
        })
        .expect("head");
    font[head + 18..head + 20].copy_from_slice(&0_u16.to_be_bytes());
    let error = Engine::new(EngineOptions {
        fonts: vec![font],
        ..EngineOptions::default()
    })
    .err()
    .expect("the font is refused");
    assert_eq!(error.code(), ErrorCode::UnsupportedFont, "{error}");
    assert!(error.message().contains("units per em"), "{error}");
}

/// A version 0 `name` table: records of platform, encoding, name ID, length
/// and string offset (language 0x409), then the string storage.
fn name_table(records: &[[u16; 5]], storage: &[u8]) -> Vec<u8> {
    let count = u16::try_from(records.len()).expect("count");
    // With more records than 16 bits can skip, the storage starts inside
    // them; strings of length 0 still lie in it.
    let storage_offset = u16::try_from(6 + 12 * records.len()).unwrap_or(u16::MAX);
    let mut table = Vec::new();
    for value in [0, count, storage_offset] {
        table.extend(value.to_be_bytes());
    }
    for &[platform, encoding, name, length, offset] in records {
        for value in [platform, encoding, 0x409, name, length, offset] {
            table.extend(value.to_be_bytes());
        }
    }
    table.extend(storage);
    table
}

/// The malformed `name` tables of the refusal test, with the problem each
/// message names.
fn malformed_name_tables() -> Vec<(&'static str, Vec<u8>, &'static str)> {
    let storage: Vec<u8> = (0..40_000_u32).map(|byte| (byte % 251) as u8).collect();
    vec![
        (
            "overlapping strings",
            name_table(&[[3, 1, 1, 39_000, 0], [3, 1, 2, 39_000, 1]], &storage),
            "more than 64 KiB",
        ),
        (
            "too many names",
            name_table(&[[3, 1, 1, 0, 0]; 5_461], &[]),
            "more than 5,460 names",
        ),
        (
            "string outside the storage",
            name_table(&[[3, 1, 1, 8, 4]], b"Name"),
            "outside its storage",
        ),
        (
            "records outside the table",
            name_table(&[[3, 1, 1, 0, 0]], &[])[..12].to_vec(),
            "more records than fit",
        ),
        (
            "storage beyond the end",
            [0_u16, 0, 100]
                .iter()
                .flat_map(|value| value.to_be_bytes())
                .collect(),
            "storage beyond its end",
        ),
        ("one byte", vec![0], "truncated"),
    ]
}

/// Refuses a font with `UNSUPPORTED_FONT` and a message naming the problem.
fn assert_refused(case: &str, font: Vec<u8>, problem: &str) {
    let error = Engine::new(EngineOptions {
        fonts: vec![font],
        ..EngineOptions::default()
    })
    .err()
    .unwrap_or_else(|| panic!("{case}: the font is refused"));
    assert_eq!(error.code(), ErrorCode::UnsupportedFont, "{case}: {error}");
    assert!(error.message().contains("name table"), "{case}: {error}");
    assert!(error.message().contains(problem), "{case}: {error}");
}

#[test]
fn fonts_whose_name_table_the_pdf_writer_cannot_subset_are_refused() {
    // Found by the `font` fuzz target: subsetter 0.2.6, the font
    // subsetter before the in-tree one, added a record's string offset and
    // length in 16 bits, which overflowed for a string ending beyond 64 KiB
    // (a panic with overflow checks while the PDF was written, a failed
    // subset without). Such fonts stay refused.
    assert_refused(
        "fuzz input",
        fixture("fonts/malformed/fuzz-name-record.otf"),
        "ends beyond 64 KiB",
    );
    // The in-tree subsetter writes the start of each kept string and the
    // storage offset after the records in 16 bits, and fails on records or
    // strings outside the table.
    for (case, table, problem) in malformed_name_tables() {
        assert_refused(case, noto_sans_with_table(b"name", &table), problem);
    }
}

#[test]
fn postscript_names_use_ascii_and_family_names_can_use_unicode() {
    let font_with_name = |postscript: &str| {
        let family: Vec<u8> = "Café".encode_utf16().flat_map(u16::to_be_bytes).collect();
        let postscript: Vec<u8> = postscript
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect();
        let family_len = u16::try_from(family.len()).expect("short family name");
        let postscript_len = u16::try_from(postscript.len()).expect("short PostScript name");
        let storage: Vec<u8> = family.into_iter().chain(postscript).collect();
        let records = [
            [3, 1, 1, family_len, 0],
            [3, 1, 6, postscript_len, family_len],
        ];
        noto_sans_with_table(b"name", &name_table(&records, &storage))
    };
    let engine = Engine::new(EngineOptions {
        fonts: vec![font_with_name("Cafe-Regular")],
        ..EngineOptions::default()
    })
    .expect("an ASCII PostScript name and a localized family are valid");
    let json = r#"{"v":1,"pages":[{"children":[{"t":"text","text":"Café"}]}]}"#;
    assert!(
        engine
            .render(json.as_bytes())
            .expect("render")
            .starts_with(b"%PDF-")
    );

    assert_refused(
        "non-ASCII PostScript name",
        font_with_name("Café-Regular"),
        "non-ASCII PostScript name",
    );
}

#[test]
fn name_records_the_pdf_writer_drops_are_not_checked() {
    // The subsetter keeps only Unicode records of name IDs 0 to 14 but 10:
    // broken Macintosh, description and font-specific records do not matter.
    let family: Vec<u8> = "Test".encode_utf16().flat_map(u16::to_be_bytes).collect();
    let table = name_table(
        &[
            [3, 1, 1, 8, 0],
            [1, 0, 1, 8, 65_530],
            [3, 1, 10, 404, 65_385],
            [3, 1, 256, 100, 0],
        ],
        &family,
    );
    let engine = Engine::new(EngineOptions {
        fonts: vec![noto_sans_with_table(b"name", &table)],
        ..EngineOptions::default()
    })
    .expect("the font registers");
    let json = r#"{"v":1,"pages":[{"children":[{"t":"text","text":"ABC abc"}]}]}"#;
    let pdf = engine.render(json.as_bytes()).expect("render");
    assert!(pdf.starts_with(b"%PDF-"));
}

#[test]
fn glyph_ids_beyond_16_bits_draw_notdef_instead_of_panicking() {
    // Found by the `font` fuzz target (Phase 7c): the PDF writer unwrapped the
    // conversion of the glyph id to 16 bits while writing the font.
    let engine = Engine::new(EngineOptions {
        fonts: vec![font_with_wide_glyph_ids()],
        ..EngineOptions::default()
    })
    .expect("the font registers");
    let json = r#"{"v":1,"pages":[{"children":[{"t":"text","text":"ABC abc"}]}]}"#;
    match engine.render(json.as_bytes()) {
        Ok(pdf) => assert!(pdf.starts_with(b"%PDF-")),
        Err(error) => assert_ne!(error.code(), ErrorCode::Internal, "{error}"),
    }
}

#[test]
fn a_hyphen_glyph_id_beyond_16_bits_leaves_soft_hyphens_plain_breaks() {
    // The space and the letters keep their glyphs, `-` maps to glyph
    // 70,000 and U+2010 is not mapped.
    let letters = "ABCD EFGH";
    let noto = engine_with(vec![noto_sans("NotoSans-Regular.ttf")], Vec::new());
    let glyphs = noto
        .layout_paragraph(letters, &ParagraphStyle::default())
        .expect("layout");
    assert_eq!(glyphs.glyphs().len(), letters.len());
    let mut groups: Vec<[u32; 3]> = letters
        .chars()
        .zip(glyphs.glyphs())
        .map(|(c, glyph)| [u32::from(c), u32::from(c), glyph.id()])
        .chain([[0x2D, 0x2D, 70_000]])
        .collect();
    groups.sort_unstable();
    let engine = Engine::new(EngineOptions {
        fonts: vec![noto_sans_with_table(b"cmap", &format_12_cmap(&groups))],
        ..EngineOptions::default()
    })
    .expect("the font registers");
    let text = "ABCD\u{AD}EFGH";
    let style = |max_width| ParagraphStyle {
        hyphens: Hyphens::Manual,
        max_width,
        ..ParagraphStyle::default()
    };
    let width = engine
        .layout_paragraph("ABCDE", &style(f32::INFINITY))
        .expect("layout")
        .width();
    // Without a usable hyphen glyph, the soft hyphen breaks like any
    // other opportunity.
    let paragraph = engine
        .layout_paragraph(text, &style(width))
        .expect("layout");
    assert_eq!(paragraph.lines().len(), 2);
    assert!(!paragraph.lines()[0].is_hyphenated());
    let document = serde_json::json!({
        "v": 1,
        "pages": [{ "children": [{
            "t": "text",
            "style": { "width": width, "fontSize": 12, "hyphens": "manual" },
            "text": text,
        }] }],
    });
    let pdf = engine
        .render(document.to_string().as_bytes())
        .expect("render");
    assert!(pdf.starts_with(b"%PDF-"));
}

#[test]
fn variable_fonts_hyphenate_with_the_hyphen_of_their_instance() {
    // The Open Sans subset has no hyphen: U+2010 gets the glyph of `…`,
    // whose advance follows the `wght` axis.
    let open_sans = fixture("fonts/OpenSans-Variable-Subset.ttf");
    let original = engine_with(vec![open_sans.clone()], Vec::new());
    let glyph_ids = |text: &str| -> Vec<u32> {
        let paragraph = original
            .layout_paragraph(text, &ParagraphStyle::default())
            .expect("layout");
        paragraph.glyphs().iter().map(|glyph| glyph.id()).collect()
    };
    let letters = "Se tings";
    let ids = glyph_ids(letters);
    assert_eq!(ids.len(), letters.len());
    let mut groups: Vec<[u32; 3]> = letters
        .chars()
        .zip(ids)
        .map(|(c, id)| [u32::from(c), u32::from(c), id])
        .chain([[0x2010, 0x2010, glyph_ids("…")[0]]])
        .collect();
    groups.sort_unstable();
    let engine = engine_with(
        vec![with_table(&open_sans, b"cmap", &format_12_cmap(&groups))],
        Vec::new(),
    );
    let style = |font_weight, max_width| ParagraphStyle {
        font_weight,
        hyphens: Hyphens::Manual,
        max_width,
        ..ParagraphStyle::default()
    };
    let hyphen = |font_weight| {
        let paragraph = engine
            .layout_paragraph("\u{2010}", &style(font_weight, f32::INFINITY))
            .expect("layout");
        paragraph.glyphs()[0].advance() * 12.0
    };
    let bold = hyphen(800);
    assert!(bold - hyphen(400) > 0.5, "{bold} {}", hyphen(400));

    let width = engine
        .layout_paragraph("Set\u{2010}", &style(800, f32::INFINITY))
        .expect("layout")
        .width();
    let paragraph = engine
        .layout_paragraph("Set\u{AD}tings", &style(800, width + 1.0))
        .expect("layout");
    let first = &paragraph.lines()[0];
    assert!(first.is_hyphenated());
    let letters: f32 = paragraph.clusters()[first.clusters()]
        .iter()
        .map(|cluster| cluster.advance())
        .sum();
    let measured = first.width() - letters;
    assert!((measured - bold).abs() < 1e-3, "{measured} {bold}");
}
