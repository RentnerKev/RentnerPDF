#![allow(clippy::expect_used)]
use super::{FontProgram, ProgramKind};
use crate::geometry::Shape;
use crate::interpreter::pdf_font::GlyphId;
use skrifa::Tag;
use skrifa::raw::tables::post::DEFAULT_GLYPH_NAMES;
use skrifa::raw::types::GlyphId16;
use skrifa::raw::{FontRef, TableProvider};
use std::sync::Arc;

/// A glyf-based SFNT font.
const TRUE_TYPE: &[u8] = include_bytes!("../../../../../fixtures/fonts/NotoSansHebrew-Regular.ttf");
/// A CFF-based SFNT font with a CID-keyed `CFF ` table.
const OPEN_TYPE_CFF: &[u8] =
    include_bytes!("../../../../../fixtures/fonts/NotoSansCJKjp-Subset.otf");

fn program(data: Vec<u8>) -> Option<FontProgram> {
    FontProgram::new(Arc::new(data), 0)
}

/// Rewrite an SFNT font with the tables `edit` keeps, as `edit` changes them.
fn rebuild(data: &[u8], edit: impl Fn(Tag, &mut Vec<u8>) -> bool) -> Vec<u8> {
    let font = FontRef::new(data).expect("valid font");
    let mut tables = Vec::new();
    for record in font.table_directory.table_records() {
        let tag = record.tag();
        let mut table = font
            .table_data(tag)
            .expect("table data")
            .as_bytes()
            .to_vec();
        if edit(tag, &mut table) {
            tables.push((tag, table));
        }
    }

    let header_len = 12 + 16 * tables.len();
    let mut out = Vec::new();
    out.extend_from_slice(&font.table_directory.sfnt_version().to_be_bytes());
    out.extend_from_slice(
        &u16::try_from(tables.len())
            .expect("table count")
            .to_be_bytes(),
    );
    // Search range, entry selector and range shift are not read.
    out.extend_from_slice(&[0; 6]);
    let mut body = Vec::new();
    for (tag, table) in &tables {
        let offset = u32::try_from(header_len + body.len()).expect("offset");
        out.extend_from_slice(&tag.to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(&u32::try_from(table.len()).expect("length").to_be_bytes());
        body.extend_from_slice(table);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    out.extend(body);
    out
}

fn without(data: &[u8], dropped: &[&[u8; 4]]) -> Vec<u8> {
    rebuild(data, |tag, _| !dropped.contains(&&tag.to_be_bytes()))
}

/// The first glyph of `program` with a non-empty outline.
fn drawn_glyph(program: &FontProgram) -> GlyphId {
    (1..u32::from(u16::MAX))
        .map(GlyphId::new)
        .find(|&glyph| !program.outline(glyph).bounding_box().is_zero_area())
        .expect("a glyph with an outline")
}

#[test]
fn programs_are_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<FontProgram>();
}

#[test]
fn complete_fonts_read_as_sfnt() {
    let true_type = program(TRUE_TYPE.to_vec()).expect("TrueType font");
    assert_eq!(true_type.kind(), ProgramKind::Sfnt);
    drawn_glyph(&true_type);
    // Only fonts that need their instructions to assemble glyphs are hinted.
    assert!(true_type.0.hinting.get().is_some_and(Option::is_none));

    let open_type = program(OPEN_TYPE_CFF.to_vec()).expect("OpenType font");
    assert_eq!(open_type.kind(), ProgramKind::Sfnt);
    assert!(open_type.has_cff_outlines());
    drawn_glyph(&open_type);
}

#[test]
fn cff_fonts_without_metrics_fall_back_to_the_cff_table() {
    let complete = program(OPEN_TYPE_CFF.to_vec()).expect("OpenType font");
    let glyph = drawn_glyph(&complete);
    let expected = complete.outline(glyph).bounding_box();

    // skrifa reads `CFF ` outlines of an SFNT only with `head`, `hhea` and `hmtx`.
    for dropped in [
        &[b"hmtx"][..],
        &[b"hhea"],
        &[b"head"],
        &[b"hmtx", b"hhea", b"head"],
    ] {
        let program = program(without(OPEN_TYPE_CFF, dropped)).expect("font with a CFF table");
        assert_eq!(program.kind(), ProgramKind::Cff, "without {dropped:?}");

        let actual = program.outline(glyph).bounding_box();
        for (a, e) in [
            (actual.x0, expected.x0),
            (actual.y0, expected.y0),
            (actual.x1, expected.x1),
            (actual.y1, expected.y1),
        ] {
            assert!(
                (a - e).abs() < 0.5,
                "without {dropped:?}: {actual:?} instead of {expected:?}"
            );
        }
    }
}

#[test]
fn fonts_without_readable_outlines_are_rejected() {
    // skrifa reads `glyf` outlines only with `head`, `hhea` and `hmtx`; without a `CFF `
    // table to fall back to, the text would be drawn empty.
    for dropped in [
        &[b"hmtx"][..],
        &[b"hhea"],
        &[b"head"],
        &[b"glyf"],
        &[b"loca"],
    ] {
        assert!(
            program(without(TRUE_TYPE, dropped)).is_none(),
            "without {dropped:?}"
        );
    }

    // A broken `CFF ` table is no fallback either.
    let broken = rebuild(OPEN_TYPE_CFF, |tag, table| {
        if tag == Tag::new(b"CFF ") {
            table.truncate(4);
        }
        tag != Tag::new(b"hmtx")
    });
    assert!(program(broken).is_none());
}

#[test]
fn advance_widths_need_units_per_em() {
    let complete = program(TRUE_TYPE.to_vec()).expect("TrueType font");
    let glyph = drawn_glyph(&complete);
    let width = complete.advance_width(glyph).expect("advance width");
    assert!(width.is_finite() && width > 0.0);

    let zero_units = rebuild(TRUE_TYPE, |tag, table| {
        if tag == Tag::new(b"head") {
            // `unitsPerEm` is at offset 18.
            table[18..20].copy_from_slice(&[0, 0]);
        }
        true
    });
    let program = program(zero_units).expect("TrueType font");
    assert_eq!(program.advance_width(glyph), None);
}

#[test]
fn glyph_names_come_from_the_post_table() {
    let font = FontRef::new(TRUE_TYPE).expect("valid font");
    let post = font.post().expect("post table");
    let num_glyphs = font.maxp().expect("maxp table").num_glyphs();
    let program = program(TRUE_TYPE.to_vec()).expect("TrueType font");

    let mut named = 0;
    for glyph in 0..num_glyphs {
        let Some(name) = post.glyph_name(GlyphId16::new(glyph)) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        named += 1;
        // The first glyph with the name.
        let first = (0..=glyph)
            .find(|&other| post.glyph_name(GlyphId16::new(other)) == Some(name))
            .unwrap_or(glyph);
        assert_eq!(
            program.glyph_by_name(name),
            Some(GlyphId::new(u32::from(first))),
            "{name}"
        );
    }

    // Names from the string data as well as standard Macintosh names.
    assert!(
        named > DEFAULT_GLYPH_NAMES.len() / 4,
        "{named} named glyphs"
    );
    assert_eq!(program.glyph_by_name("no such glyph"), None);
}
