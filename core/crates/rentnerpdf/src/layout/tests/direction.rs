//! `dir` in layout: right-to-left flex rows, tables, logical sides,
//! alignment and the `rtl:`/`ltr:` variants, read from the display list.

use std::sync::LazyLock;

use crate::display::{DisplayItem, DisplayList, GlyphRunRef};
use crate::engine::FontSet;
use crate::layout::layout;
use crate::limits::Limits;
use crate::parallel::Parallel;
use crate::style::style_document;
use crate::test_support::font_registry;

/// Noto Sans and the Arabic and Hebrew fallback faces.
static FONTS: LazyLock<FontSet> = LazyLock::new(|| {
    let fonts = font_registry([
        "web/src/fonts/NotoSans-Regular.ttf",
        "fixtures/fonts/NotoSansHebrew-Regular.ttf",
        "fixtures/fonts/NotoNaskhArabic-Regular.ttf",
    ]);
    FontSet::new(0, 0, fonts)
});

/// The display list of a one-page A4 document with `children` (IR JSON)
/// and the document attributes `meta` (JSON object fields, may be empty).
fn display(meta: &str, children: &str) -> DisplayList {
    let json = format!(
        r#"{{"v":1,"meta":{{{meta}}},"pages":[{{"className":"p-10","children":[{children}]}}]}}"#
    );
    display_document(&json)
}

fn display_document(json: &str) -> DisplayList {
    let limits = Limits::default();
    let ir =
        crate::decode::decode(json.as_bytes(), &[] as &[&[u8]], &limits).expect("valid document");
    let assets = super::load_assets(&ir, Vec::new(), &FONTS, &limits).expect("assets");
    let (styles, warnings) = style_document(&ir, &super::STYLES, false).expect("styles");
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = super::text_context(FONTS.registry(), &limits);
    layout(&ir, styles, text, Parallel::default(), &assets)
        .expect("layout")
        .display
}

fn page_runs(list: &DisplayList, page: usize) -> impl Iterator<Item = GlyphRunRef<'_>> {
    list.pages[page].glyph_runs()
}

fn runs(list: &DisplayList) -> Vec<GlyphRunRef<'_>> {
    page_runs(list, 0).collect()
}

/// Left edge of the first glyph run whose text is `text`.
fn x_of(list: &DisplayList, text: &str) -> f32 {
    runs(list)
        .iter()
        .find(|run| run.text == text)
        .unwrap_or_else(|| panic!("no run {text:?}"))
        .x
}

#[test]
fn mixed_direction_runs_keep_their_band_and_glyph_order_across_a_page_break() {
    let list = display_document(include_str!(
        "../../../../../../fixtures/text/bidi-bands.json"
    ));
    assert_eq!(list.pages.len(), 2);
    // The occupied region and the first band leave room for the unshifted
    // item alone. The following band must move whole to the mirrored page.
    let occupied = page_runs(&list, 0).next().expect("occupied region");
    super::assert_close(right_of(occupied), 208.0);
    let run = |text: &str| {
        page_runs(&list, 1)
            .find(|run| run.text.trim() == text)
            .unwrap_or_else(|| panic!("missing {text:?} on the continuation"))
    };
    let hebrew = run("שלום");
    let latin = run("PDF 27");
    let left = run("End");
    super::assert_close(right_of(hebrew), 192.0);
    super::assert_close(left.x, 12.0);
    super::assert_close(hebrew.baseline - left.baseline, 22.0);
    assert!(run("Final 39").baseline > hebrew.baseline);

    // Cursive attachments can put parts of the same word in separate runs.
    // Read glyphs left to right across the three scripts on the right item.
    let mut right: Vec<_> = page_runs(&list, 1)
        .filter(|run| (run.baseline - hebrew.baseline).abs() < super::EPSILON)
        .collect();
    right.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut painted = String::new();
    for run in right {
        let font = FONTS
            .registry()
            .infos()
            .nth(run.font.id.index())
            .expect("registered face");
        let family = match run.text.chars().next().expect("run text") {
            '\u{0590}'..='\u{05ff}' => "Noto Sans Hebrew",
            '\u{0600}'..='\u{06ff}' => "Noto Naskh Arabic",
            _ => "Noto Sans",
        };
        assert_eq!(font.family(), family);
        let mut previous = None;
        for glyph in run.glyphs {
            assert_ne!(glyph.id, 0, "{family}: missing glyph");
            let range = glyph.text();
            if previous.as_ref() != Some(&range) {
                painted.push_str(&run.text[range.clone()]);
                previous = Some(range);
            }
        }
    }
    assert!(left.x < latin.x && right_of(latin) < hebrew.x);
    assert_eq!(painted, "PDF 27 ابحرم םולש");
}

#[test]
fn the_visible_rtl_soft_hyphen_is_at_the_left_of_the_line() {
    let list = display(
        r#""dir":"rtl""#,
        r#"{"t":"text","className":"w-[26pt] text-[12pt]","text":"מח\u00adברת"}"#,
    );
    let runs = runs(&list);
    let first_baseline = runs[0].baseline;
    let mut positions = Vec::new();
    for run in runs
        .iter()
        .filter(|run| (run.baseline - first_baseline).abs() < super::EPSILON)
    {
        let mut x = run.x;
        for glyph in run.glyphs {
            positions.push((&run.text[glyph.text()], glyph.id, x));
            x += glyph.advance * run.size;
        }
    }
    positions.sort_by(|left, right| left.2.total_cmp(&right.2));
    assert_eq!(
        positions
            .iter()
            .map(|(text, _, _)| *text)
            .collect::<Vec<_>>(),
        ["\u{AD}", "ח", "מ"],
        "{positions:?}"
    );
    // Noto Sans Hebrew uses glyph 49 for the visible U+2010. Its logical
    // mapping stays on the original U+00AD.
    assert_eq!(positions[0].1, 49);
    assert!(positions[0].2 < positions[1].2);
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

#[test]
fn relative_offsets_with_both_sides_follow_the_containing_direction() {
    let x = |dir: &str, inset: &str| {
        let children = format!(
            r#"{{"t":"view","dir":"{dir}","className":"w-[200pt]","children":[{{"t":"text","className":"relative w-[50pt] {inset}","text":"Moved"}}]}}"#
        );
        x_of(&display("", &children), "Moved")
    };
    // Left to right, `left` wins; right to left, `right` does.
    super::assert_close(x("ltr", "left-[10pt]") - x("ltr", ""), 10.0);
    super::assert_close(
        x("ltr", "left-[10pt] right-[20pt]"),
        x("ltr", "left-[10pt]"),
    );
    super::assert_close(x("rtl", "right-[20pt]") - x("rtl", ""), -20.0);
    super::assert_close(
        x("rtl", "left-[10pt] right-[20pt]"),
        x("rtl", "right-[20pt]"),
    );
}

/// Left edge of the first rectangle filled with red.
fn red_x(list: &DisplayList) -> f32 {
    list.pages[0]
        .items
        .iter()
        .find_map(|item| match item {
            DisplayItem::Rect(rect)
                if (rect.fill.r, rect.fill.g, rect.fill.b) == (1.0, 0.0, 0.0) =>
            {
                Some(rect.x)
            }
            _ => None,
        })
        .expect("a red rectangle")
}

#[test]
fn absolute_boxes_without_horizontal_insets_start_at_the_right_in_rtl() {
    // The page's content box starts at 30 pt.
    let badge = r#"{"t":"view","className":"absolute top-[2pt] w-[20pt] h-[10pt] bg-[#ff0000]"}"#;
    let container = |dir: &str, class: &str| {
        format!(
            r#"{{"t":"view","dir":"{dir}","className":"relative w-[200pt] h-[40pt] {class}","children":[{badge}]}}"#
        )
    };
    let x = |children: &str| red_x(&display("", children));
    super::assert_close(x(&container("ltr", "")), 30.0);
    super::assert_close(x(&container("rtl", "")), 210.0);
    super::assert_close(x(&container("rtl", "px-[5pt] border-[1pt]")), 204.0);
    super::assert_close(x(&container("rtl", "grid grid-cols-2")), 210.0);
    // The static position is in the box's right-to-left parent, here the
    // left half of a left-to-right containing block.
    let nested = format!(
        r#"{{"t":"view","className":"relative w-[200pt] h-[40pt]","children":[{{"t":"view","dir":"rtl","className":"w-[100pt]","children":[{badge}]}}]}}"#
    );
    super::assert_close(x(&nested), 110.0);
    // A shrink-to-fit box ends at the right edge too.
    let text = r#"{"t":"view","dir":"rtl","className":"relative w-[200pt] h-[40pt]","children":[{"t":"text","className":"absolute top-[2pt]","text":"Badge"}]}"#;
    let list = display("", text);
    let run = runs(&list)
        .into_iter()
        .find(|run| run.text == "Badge")
        .expect("Badge");
    assert!((right_of(run) - 230.0).abs() < 0.5, "{}", right_of(run));
}

#[test]
fn boxes_wider_than_an_rtl_container_overflow_to_the_left_despite_auto_margins() {
    // A 150 pt box in a 100 pt container at 30 pt: auto margins count as
    // zero, and right to left, the box keeps its right margin.
    let wide = |dir: &str, class: &str| {
        red_x(&display(
            "",
            &format!(
                r#"{{"t":"view","dir":"{dir}","className":"w-[100pt]","children":[{{"t":"view","className":"w-[150pt] h-[10pt] bg-[#ff0000] {class}"}}]}}"#
            ),
        ))
    };
    super::assert_close(wide("ltr", "mx-auto"), 30.0);
    super::assert_close(wide("ltr", "ml-auto"), 30.0);
    super::assert_close(wide("rtl", ""), -20.0);
    super::assert_close(wide("rtl", "mx-auto"), -20.0);
    super::assert_close(wide("rtl", "mr-auto"), -20.0);
    super::assert_close(wide("rtl", "ml-[5pt] mr-auto"), -20.0);
    let positioned = |dir: &str| {
        red_x(&display(
            "",
            &format!(
                r#"{{"t":"view","dir":"{dir}","className":"relative w-[100pt] h-[40pt]","children":[{{"t":"view","className":"absolute inset-x-0 top-0 w-[150pt] h-[10pt] mx-auto bg-[#ff0000]"}}]}}"#
            ),
        ))
    };
    super::assert_close(positioned("ltr"), 30.0);
    super::assert_close(positioned("rtl"), -20.0);
}

/// Right edge of a glyph run, in points.
fn right_of(run: GlyphRunRef<'_>) -> f32 {
    run.x + run.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * run.size
}

#[test]
fn justified_rtl_lines_fill_the_width_word_by_word() {
    // A 150 pt wide justified Hebrew paragraph (its box sits at the left of
    // the left-to-right page): each line but the last is painted word by
    // word from its right edge to its left edge, with the stretched spaces
    // between the words.
    let text = r#"{"t":"text","dir":"rtl","className":"w-[150pt] text-justify","text":"שלום עולם זה טקסט ארוך בעברית שמתפרש על פני כמה שורות כדי לבדוק יישור לשני הצדדים"}"#;
    let list = display("", text);
    let runs = runs(&list);
    let mut baselines: Vec<f32> = runs.iter().map(|run| run.baseline).collect();
    baselines.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    assert!(baselines.len() > 2, "several lines");
    let left_edge = 30.0;
    let right_edge = left_edge + 150.0;
    // The first word is the rightmost run of the first line.
    let first_line = runs
        .iter()
        .filter(|run| (run.baseline - baselines[0]).abs() < 0.01)
        .max_by(|a, b| a.x.total_cmp(&b.x))
        .expect("run");
    assert_eq!(first_line.text, "שלום");
    for baseline in &baselines[..baselines.len() - 1] {
        let mut line: Vec<GlyphRunRef<'_>> = runs
            .iter()
            .copied()
            .filter(|run| (run.baseline - baseline).abs() < 0.01)
            .collect();
        assert!(line.len() > 2, "words and spaces are separate runs");
        line.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert!((line[0].x - left_edge).abs() < 0.05, "starts at the left");
        let last = line.last().expect("run");
        assert!(
            (right_of(*last) - right_edge).abs() < 0.05,
            "ends at the right"
        );
        for pair in line.windows(2) {
            assert!(
                (right_of(pair[0]) - pair[1].x).abs() < 0.05,
                "runs tile the line"
            );
        }
    }
}
