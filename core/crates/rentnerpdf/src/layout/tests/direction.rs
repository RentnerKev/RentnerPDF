//! `dir` in layout: right-to-left flex rows, tables, logical sides,
//! alignment and the `rtl:`/`ltr:` variants, read from the display list.

use std::path::PathBuf;
use std::sync::LazyLock;

use crate::assets::{self, AssetCache};
use crate::display::{DisplayItem, DisplayList, GlyphRun};
use crate::layout::layout;
use crate::limits::Limits;
use crate::parallel::Parallel;
use crate::style::style_document;
use crate::text::{FontOrigin, FontRegistry};

/// Noto Sans and Noto Sans Hebrew.
static FONTS: LazyLock<FontRegistry> = LazyLock::new(|| {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut fonts = FontRegistry::default();
    for path in [
        "web/src/fonts/NotoSans-Regular.ttf",
        "fixtures/fonts/NotoSansHebrew-Regular.ttf",
    ] {
        let data = std::fs::read(root.join(path)).expect("font");
        fonts.register(data, FontOrigin::User).expect("valid font");
    }
    fonts
});

/// The display list of a one-page A4 document with `children` (IR JSON)
/// and the document attributes `meta` (JSON object fields, may be empty).
fn display(meta: &str, children: &str) -> DisplayList {
    let json = format!(
        r#"{{"v":0,"meta":{{{meta}}},"pages":[{{"className":"p-10","children":[{children}]}}]}}"#
    );
    let limits = Limits::default();
    let ir = crate::decode::decode(json.as_bytes(), &[], &limits).expect("valid document");
    let assets = assets::load(
        &ir,
        Vec::new(),
        &AssetCache::new(0),
        &FONTS,
        &limits,
        &super::NOT_CANCELLED,
    )
    .expect("assets");
    let (styles, warnings) = style_document(&ir, &super::STYLES, false).expect("styles");
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = super::text_context(&FONTS, &limits);
    layout(&ir, &styles, text, Parallel::new(None), &assets)
        .expect("layout")
        .display
}

fn runs(list: &DisplayList) -> Vec<&GlyphRun> {
    list.pages[0]
        .items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Glyphs(run) => Some(run),
            _ => None,
        })
        .collect()
}

/// Left edge of the first glyph run whose text is `text`.
fn x_of(list: &DisplayList, text: &str) -> f32 {
    runs(list)
        .iter()
        .find(|run| run.text == text)
        .unwrap_or_else(|| panic!("no run {text:?}"))
        .x
}

fn row(dir: &str) -> String {
    format!(
        r#"{{"t":"view","dir":"{dir}","className":"flex flex-row gap-4","children":[{{"t":"text","text":"Alpha"}},{{"t":"text","text":"Beta"}}]}}"#
    )
}

#[test]
fn rtl_flex_rows_start_at_the_right() {
    let ltr = display("", &row("ltr"));
    assert!(x_of(&ltr, "Alpha") < x_of(&ltr, "Beta"));
    let rtl = display("", &row("rtl"));
    assert!(x_of(&rtl, "Alpha") > x_of(&rtl, "Beta"));
    // The first item touches the right edge of the content box (A4 width
    // minus 40 px = 30 pt padding per side).
    let alpha = runs(&rtl)
        .into_iter()
        .find(|run| run.text == "Alpha")
        .expect("Alpha");
    let width: f32 = alpha.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * alpha.size;
    assert!((alpha.x + width - (595.28 - 30.0)).abs() < 0.5);
}

#[test]
fn the_document_dir_applies_to_every_page() {
    let list = display(r#""dir":"rtl""#, &row("rtl").replace(r#""dir":"rtl","#, ""));
    assert!(x_of(&list, "Alpha") > x_of(&list, "Beta"));
}

#[test]
fn dir_auto_on_a_container_follows_its_first_strong_character() {
    let children = r#"{"t":"view","dir":"auto","className":"flex flex-row gap-4","children":[{"t":"text","text":"שלום"},{"t":"text","text":"Beta"}]}"#;
    let list = display("", children);
    assert!(x_of(&list, "שלום") > x_of(&list, "Beta"));
}

#[test]
fn without_dir_layout_stays_left_to_right() {
    let children = r#"{"t":"view","className":"flex flex-row gap-4","children":[{"t":"text","text":"שלום"},{"t":"text","text":"Beta"}]}"#;
    let list = display("", children);
    assert!(x_of(&list, "שלום") < x_of(&list, "Beta"));
}

#[test]
fn rtl_tables_place_the_first_column_at_the_right() {
    let table = |dir: &str| {
        format!(
            r#"{{"t":"table","dir":"{dir}","columns":[{{"width":"100pt"}},{{"width":"100pt"}}],"children":[{{"t":"row","children":[{{"t":"cell","children":[{{"t":"text","text":"First"}}]}},{{"t":"cell","children":[{{"t":"text","text":"Second"}}]}}]}}]}}"#
        )
    };
    let ltr = display("", &table("ltr"));
    assert!(x_of(&ltr, "First") < x_of(&ltr, "Second"));
    let rtl = display("", &table("rtl"));
    assert!(x_of(&rtl, "First") > x_of(&rtl, "Second"));
    // Cells keep their widths: the second column starts 100 pt left of
    // the first.
    let first_cell = 595.28 - 30.0 - 100.0;
    assert!(x_of(&rtl, "First") >= first_cell - 0.5);
    assert!(x_of(&rtl, "Second") < first_cell);
}

#[test]
fn logical_padding_and_start_alignment_follow_the_direction() {
    let text = |dir: &str| {
        format!(r#"{{"t":"text","dir":"{dir}","className":"ps-10 text-start","text":"Start"}}"#)
    };
    let ltr = display("", &text("ltr"));
    // 30 pt page padding plus 30 pt inline-start padding on the left.
    assert!((x_of(&ltr, "Start") - 60.0).abs() < 0.5);
    let rtl = display("", &text("rtl"));
    let run = runs(&rtl)
        .into_iter()
        .find(|run| run.text == "Start")
        .expect("Start");
    let width: f32 = run.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * run.size;
    // Right-aligned against the padding on the right.
    assert!((run.x + width - (595.28 - 60.0)).abs() < 0.5);
}

#[test]
fn rtl_and_ltr_variants_follow_dir() {
    let text = |dir: &str| {
        format!(
            r#"{{"t":"text","dir":"{dir}","className":"ltr:text-red-600 rtl:text-blue-600","text":"Variant"}}"#
        )
    };
    let fill = |list: &DisplayList| {
        runs(list)
            .into_iter()
            .find(|run| run.text == "Variant")
            .expect("Variant")
            .fill
    };
    let ltr = fill(&display("", &text("ltr")));
    let rtl = fill(&display("", &text("rtl")));
    assert!(ltr.r > ltr.b, "red in ltr");
    assert!(rtl.b > rtl.r, "blue in rtl");
}
