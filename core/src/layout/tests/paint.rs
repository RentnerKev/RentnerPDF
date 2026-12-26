//! What the painter adds around boxes and lines: `overflow` clips (also of
//! positioned descendants and of boxes split across pages), text decoration
//! lines and numeric font variants. Shapes themselves are tested in
//! `layout::paint::shapes`.

use super::{lay_out, view};
use crate::display::{ArtifactKind, DisplayItem, DisplayList, Mark, Segment};
use crate::engine::FontSet;
use crate::limits::Limits;
use crate::parallel::Parallel;
use crate::style::style_document;

fn text(text: &str, class: &str) -> String {
    format!(r#"{{"t":"text","text":"{text}","className":"{class}"}}"#)
}

/// The display list of one page template 200 pt wide and `height` tall.
fn paint(height: f32, children: &[String]) -> DisplayList {
    lay_out(&format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":{height}}},"children":[{}]}}]}}"#,
        children.join(",")
    ))
    .display()
}

/// The text of each glyph run on `page` with the number of clips around it.
fn clipped_texts(list: &DisplayList, page: usize) -> Vec<(String, usize)> {
    let mut depth = 0_usize;
    let mut texts = Vec::new();
    let page = &list.pages[page];
    for item in &page.items {
        match item {
            DisplayItem::PushClip(_) => depth += 1,
            DisplayItem::PopClip => depth = depth.checked_sub(1).expect("balanced clips"),
            DisplayItem::Glyphs(run) => texts.push((page.glyphs.get(run).text.to_owned(), depth)),
            _ => {}
        }
    }
    assert_eq!(depth, 0, "every clip ends on its page");
    texts
}

fn depth_of(texts: &[(String, usize)], text: &str) -> usize {
    texts
        .iter()
        .find(|(run, _)| run.contains(text))
        .unwrap_or_else(|| panic!("no run of {text:?} in {texts:?}"))
        .1
}

#[test]
fn overflow_clips_to_the_rounded_padding_box() {
    let list = paint(
        200.0,
        &[view(
            "overflow-hidden rounded-[6pt] border-[2pt] p-[3pt] h-[30pt]",
            &[text("Clipped", "")],
        )],
    );
    let clip = list.pages[0]
        .items
        .iter()
        .find_map(|item| match item {
            DisplayItem::PushClip(path) => Some(path),
            _ => None,
        })
        .expect("a clip");
    let points: Vec<(f32, f32)> = clip
        .segments
        .iter()
        .filter_map(|segment| match *segment {
            Segment::MoveTo(x, y) | Segment::LineTo(x, y) | Segment::CubicTo(.., x, y) => {
                Some((x, y))
            }
            _ => None,
        })
        .collect();
    let left = points.iter().map(|point| point.0).fold(f32::MAX, f32::min);
    let right = points.iter().map(|point| point.0).fold(f32::MIN, f32::max);
    let bottom = points.iter().map(|point| point.1).fold(f32::MIN, f32::max);
    assert_eq!((left, right, bottom), (2.0, 198.0, 28.0));
    assert!(
        clip.segments
            .iter()
            .any(|segment| matches!(segment, Segment::CubicTo(..))),
        "4pt inner radii round the clip"
    );
    assert_eq!(depth_of(&clipped_texts(&list, 0), "Clipped"), 1);
}

#[test]
fn positioned_descendants_are_clipped_by_boxes_around_their_containing_block() {
    let list = paint(
        200.0,
        &[
            view(
                "relative overflow-hidden h-[20pt]",
                &[text("Inside", ""), text("Below", "absolute top-[40pt]")],
            ),
            // The page is the containing block: the clip does not apply.
            view(
                "overflow-hidden h-[20pt]",
                &[text("Escapes", "absolute top-[100pt]")],
            ),
            view(
                "overflow-hidden h-[20pt]",
                &[view("relative", &[text("Nested", "absolute top-[30pt]")])],
            ),
        ],
    );
    let texts = clipped_texts(&list, 0);
    assert_eq!(depth_of(&texts, "Inside"), 1);
    assert_eq!(depth_of(&texts, "Below"), 1);
    assert_eq!(depth_of(&texts, "Escapes"), 0);
    assert_eq!(depth_of(&texts, "Nested"), 1);
}

#[test]
fn nested_overflow_clips_link_rectangles_and_restores_siblings() {
    let link = |class: &str| {
        format!(r##"{{"t":"view","href":"#dest","className":"{class}","children":[]}}"##)
    };
    let list = paint(
        200.0,
        &[
            view(
                "relative overflow-hidden w-[70pt] h-[50pt] border-[2pt]",
                &[view(
                    "absolute left-[20pt] top-[10pt] overflow-clip w-[80pt] h-[30pt]",
                    &[
                        link("absolute left-[30pt] top-[20pt] w-[40pt] h-[20pt]"),
                        link("absolute left-[50pt] top-0 w-[10pt] h-[10pt]"),
                        link("absolute left-0 top-[30pt] w-[10pt] h-[10pt]"),
                    ],
                )],
            ),
            link("overflow-hidden border-[2pt] w-[80pt] h-[10pt]"),
            r#"{"t":"view","id":"dest","children":[]}"#.to_owned(),
        ],
    );
    let areas: Vec<_> = list.pages[0]
        .links
        .iter()
        .map(|link| (link.x, link.y, link.width, link.height))
        .collect();
    assert_eq!(areas, [(52.0, 32.0, 16.0, 10.0), (0.0, 50.0, 80.0, 10.0)]);
}

#[test]
fn split_links_are_clipped_on_each_output_page() {
    let list = paint(
        60.0,
        &[view(
            "overflow-hidden w-[40pt]",
            &[r##"{"t":"view","id":"dest","href":"#dest","className":"w-[65pt]","children":[{"t":"text","text":"A\nB\nC\nD\nE\nF\nG\nH"}]}"##.to_owned()],
        )],
    );
    assert!(list.pages.len() > 1);
    for page in &list.pages {
        let [link] = page.links.as_slice() else {
            panic!("expected one link fragment on every page")
        };
        assert_eq!((link.x, link.width), (0.0, 40.0));
        assert!(link.height > 0.0 && link.y + link.height <= page.height);
    }
}

#[test]
fn a_clipped_box_split_across_pages_clips_each_part() {
    let lines: Vec<String> = (1..=8).map(|line| format!("Line{line}")).collect();
    let list = paint(
        60.0,
        &[view(
            "overflow-hidden rounded-[4pt] border-[1pt]",
            &[text(&lines.join("\\n"), "")],
        )],
    );
    assert!(list.pages.len() >= 3, "{} pages", list.pages.len());
    for page in 0..list.pages.len() {
        let texts = clipped_texts(&list, page);
        assert!(!texts.is_empty(), "page {page}");
        assert!(
            texts.iter().all(|(_, depth)| *depth == 1),
            "page {page}: {texts:?}"
        );
    }
}

#[test]
fn truncated_text_ends_with_an_ellipsis_in_its_clipped_box() {
    let list = paint(
        200.0,
        &[text(
            "Invoice for the long project name",
            "truncate w-[60pt]",
        )],
    );
    let texts = clipped_texts(&list, 0);
    assert_eq!(
        texts,
        [("Invoice f".to_owned(), 1), ("…".to_owned(), 1)],
        "one line inside the text's own clip"
    );
    let clip = list.pages[0]
        .items
        .iter()
        .find_map(|item| match item {
            DisplayItem::PushClip(path) => Some(path),
            _ => None,
        })
        .expect("a clip");
    let right = clip
        .segments
        .iter()
        .filter_map(|segment| match *segment {
            Segment::MoveTo(x, _) | Segment::LineTo(x, _) => Some(x),
            _ => None,
        })
        .fold(f32::MIN, f32::max);
    assert_eq!(right, 60.0);
}

#[test]
fn decorations_reach_in_flow_descendants_with_the_decorating_color() {
    let list = paint(
        200.0,
        &[
            view(
                "underline text-[#ff0000]",
                &[
                    text("Own", ""),
                    text("Kept", "no-underline text-[#000000]"),
                    text("Lifted", "absolute top-[150pt]"),
                ],
            ),
            text("Struck", "line-through decoration-[#00ff00]"),
            text("Plain", ""),
        ],
    );
    let items = &list.pages[0].items;
    let baseline = |word: &str| {
        list.pages[0]
            .glyph_runs()
            .find(|run| run.text.contains(word))
            .map(|run| run.baseline)
            .unwrap_or_else(|| panic!("no run of {word}"))
    };
    let lines: Vec<(f32, [f32; 3])> = items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Rect(rect) => Some((rect.y, [rect.fill.r, rect.fill.g, rect.fill.b])),
            _ => None,
        })
        .collect();
    let red = [1.0, 0.0, 0.0];
    let below = |word: &str, color: [f32; 3]| {
        let baseline = baseline(word);
        lines
            .iter()
            .any(|&(y, fill)| fill == color && y > baseline && y < baseline + 3.0)
    };
    // `no-underline` and another color do not change the parent's line.
    assert!(below("Own", red) && below("Kept", red));
    assert!(!below("Lifted", red), "absolutely positioned boxes");
    let struck = baseline("Struck");
    assert!(
        lines
            .iter()
            .any(|&(y, fill)| fill == [0.0, 1.0, 0.0] && y < struck && y > struck - 12.0)
    );
    assert_eq!(lines.len(), 3, "{lines:?}");
}

/// The display list of `json` as the writer gets it: tagged documents
/// carry marks.
pub(super) fn prepared(json: &str) -> DisplayList {
    prepared_with(json, &super::FONTS)
}

pub(super) fn prepared_with(json: &str, fonts: &FontSet) -> DisplayList {
    let limits = Limits::default();
    let ir = crate::decode::decode(json.as_bytes(), &[] as &[&[u8]], &limits).expect("document");
    let assets = super::load_assets(&ir, Vec::new(), fonts, &limits).expect("assets");
    let (styles, _) = style_document(&ir, &super::STYLES, false).expect("styles");
    let text = super::text_context(fonts.registry(), &limits);
    crate::layout::layout(&ir, styles, text, Parallel::default(), &assets)
        .expect("layout")
        .display
}

#[test]
fn decorations_of_plain_and_inline_text_are_artifacts() {
    let list = prepared(
        r#"{"v":1,"tagged":true,"meta":{"lang":"en"},"pages":[{"children":[
            {"t":"text","className":"underline","text":"One\nTwo"},
            {"t":"text","text":[{"t":"span","className":"underline","text":"Three"}]}]}]}"#,
    );
    let page = &list.pages[0];
    let mark = |index: usize| {
        page.marks
            .iter()
            .rfind(|span| span.start <= index)
            .map(|span| span.mark)
    };
    let mut kinds = Vec::new();
    for (index, item) in page.items.iter().enumerate() {
        match (item, mark(index)) {
            (DisplayItem::Glyphs(_), Some(Mark::Content(_))) => kinds.push("content"),
            (DisplayItem::Rect(_), Some(Mark::Artifact(ArtifactKind::Layout))) => {
                kinds.push("artifact");
            }
            (item, mark) => panic!("{} at {index} marked {mark:?}", kinds_of(item)),
        }
    }
    // Each line's glyphs, then its underline.
    assert_eq!(
        kinds,
        [
            "content", "artifact", "content", "artifact", "content", "artifact"
        ]
    );
}

fn kinds_of(item: &DisplayItem) -> &'static str {
    match item {
        DisplayItem::Glyphs(_) => "glyphs",
        DisplayItem::Rect(_) => "rect",
        _ => "item",
    }
}

#[test]
fn span_backgrounds_keep_their_own_band_behind_nested_spans() {
    let list = paint(
        200.0,
        &[
            r#"{"t":"text","text":["Price ",{"t":"span","className":"bg-[#ffff00]","text":["is ",{"t":"span","className":"text-[30pt]","text":"42"}," EUR"]}]}"#
                .to_owned(),
        ],
    );
    let bands: Vec<(f32, f32)> = list.pages[0]
        .items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Rect(rect)
                if (rect.fill.r, rect.fill.g, rect.fill.b) == (1.0, 1.0, 0.0) =>
            {
                Some((rect.y, rect.height))
            }
            _ => None,
        })
        .collect();
    assert_eq!(bands.len(), 3, "{bands:?}");
    for band in &bands {
        assert!(
            (band.0 - bands[0].0).abs() < 1e-3 && (band.1 - bands[0].1).abs() < 1e-3,
            "one band behind the whole span: {bands:?}"
        );
    }
}

#[test]
fn numeric_variants_combine_per_element_and_replace_inherited_ones() {
    // Noto Sans has tabular figures by default and proportional ones with
    // `pnum`.
    let list = paint(
        200.0,
        &[
            text("1111", ""),
            text("1111", "proportional-nums"),
            text("1111", "proportional-nums normal-nums"),
            view(
                "proportional-nums",
                &[text("1111", ""), text("1111", "slashed-zero")],
            ),
        ],
    );
    // Advances per em.
    let widths: Vec<f32> = list.pages[0]
        .glyph_runs()
        .map(|run| run.glyphs.iter().map(|glyph| glyph.advance).sum())
        .collect();
    let [default, proportional, reset, inherited, own] = widths[..] else {
        panic!("five runs: {widths:?}")
    };
    assert!(proportional < default - 0.1, "{widths:?}");
    assert_eq!(reset, default, "normal-nums resets the variants");
    assert_eq!(inherited, proportional);
    assert_eq!(
        own, default,
        "an element's own utilities replace the inherited ones"
    );
}

/// Table rows keep `relative` but are never a containing block.
#[test]
fn positioned_content_of_a_relative_row_leaves_the_clip_around_the_table() {
    let badge = view(
        "absolute top-0 right-0 w-10 h-5 bg-red-500",
        &[text("Badge", "")],
    );
    for (row, cell, clips) in [
        ("relative", "", 0),
        ("", "", 0),
        ("relative", "relative", 1),
    ] {
        let table = format!(
            r#"{{"t":"table","children":[{{"t":"row","className":"{row}","children":[{{"t":"cell","className":"{cell}","children":[{},{badge}]}}]}}]}}"#,
            text("Cell", "")
        );
        for outline in ["", " outline-2"] {
            let class = format!("mt-10 overflow-hidden rounded-lg{outline}");
            let list = paint(200.0, &[view(&class, std::slice::from_ref(&table))]);
            let texts = clipped_texts(&list, 0);
            assert_eq!(depth_of(&texts, "Cell"), 1);
            assert_eq!(
                depth_of(&texts, "Badge"),
                clips,
                "{row:?} {cell:?} {outline:?}"
            );
        }
    }
}
