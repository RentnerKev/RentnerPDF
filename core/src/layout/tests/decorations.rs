//! Lines under, over and through texts with a style, thickness or distance
//! of their own. The places and shapes are those of Chromium. Texts are 20 pt
//! tall, so that the font puts an underline 2 pt below the baseline.

use super::paint::{prepared, prepared_with};
use super::{lay_out, view};
use crate::display::{
    ArtifactKind, DisplayItem, DisplayPage, FilledRect, LineCap, Mark, Segment, StrokedPath,
};
use crate::engine::FontSet;
use crate::test_support::font_registry;

const PAGE: &str = r#"{"v":1,"pages":[{"size":{"width":400,"height":200},"children":["#;

fn page(children: &str) -> DisplayPage {
    let mut list = lay_out(&format!("{PAGE}{children}]}}]}}")).display();
    assert_eq!(list.pages.len(), 1);
    list.pages.remove(0)
}

fn text(class: &str) -> String {
    format!(r#"{{"t":"text","text":"Lines","className":"text-[20pt] {class}"}}"#)
}

fn rects(page: &DisplayPage) -> Vec<&FilledRect> {
    page.items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Rect(rect) => Some(rect),
            _ => None,
        })
        .collect()
}

fn strokes(page: &DisplayPage) -> Vec<&StrokedPath> {
    page.items
        .iter()
        .filter_map(|item| match item {
            DisplayItem::Stroke(stroke) => Some(&**stroke),
            _ => None,
        })
        .collect()
}

fn baseline(page: &DisplayPage) -> f32 {
    page.glyph_runs().next().expect("a run").baseline
}

/// The tops below the baseline and the thicknesses of the lines of a text.
fn lines(class: &str) -> Vec<(f32, f32)> {
    let page = page(&text(class));
    let baseline = baseline(&page);
    let round = |value: f32| (value * 100.0).round() / 100.0;
    rects(&page)
        .iter()
        .map(|rect| (round(rect.y - baseline), round(rect.height)))
        .collect()
}

/// `u` for a line, `t` for glyphs, in paint order.
fn order(page: &DisplayPage) -> String {
    page.items
        .iter()
        .map(|item| match item {
            DisplayItem::Glyphs(_) => 't',
            DisplayItem::Rect(_) | DisplayItem::Stroke(_) => 'u',
            _ => '?',
        })
        .collect()
}

#[test]
fn thickness_grows_away_from_the_text() {
    let [(underline, thin)] = lines("underline")[..] else {
        panic!("one line");
    };
    let [(overline, _)] = lines("overline")[..] else {
        panic!("one line");
    };
    let [(through, struck)] = lines("line-through")[..] else {
        panic!("one line");
    };
    // The top of an underline stays, unless the line is so thick that it
    // would touch the text.
    assert_eq!(lines("underline decoration-[2pt]"), [(underline, 2.0)]);
    assert_eq!(lines("underline decoration-[8pt]"), [(4.0, 8.0)]);
    // The lower edge of an overline stays, and the middle of a line through
    // the text.
    let close = |lines: &[(f32, f32)], top: f32, thickness: f32| {
        assert!(
            matches!(lines, [(y, height)] if (y - top).abs() < 0.02 && *height == thickness),
            "{lines:?}, expected {top}"
        );
    };
    let over = lines("overline decoration-[4pt]");
    close(&over, overline + thin - 4.0, 4.0);
    let crossed = lines("line-through decoration-[4pt]");
    close(&crossed, through + struck / 2.0 - 2.0, 4.0);
}

#[test]
fn an_offset_moves_the_underline_only() {
    let [(_, thin)] = lines("underline")[..] else {
        panic!("one line");
    };
    assert_eq!(lines("underline underline-offset-[5pt]"), [(5.0, thin)]);
    assert_eq!(
        lines("underline decoration-[2pt] underline-offset-[-3pt]"),
        [(-3.0, 2.0)]
    );
    // Percentages take the font size.
    assert_eq!(
        lines("underline decoration-[10%] underline-offset-[25%]"),
        [(5.0, 2.0)]
    );
    for line in ["overline", "line-through"] {
        assert_eq!(
            lines(&format!("{line} underline-offset-8")),
            lines(line),
            "{line}"
        );
    }
    // As the font wants it, like without a class.
    for class in [
        "decoration-auto",
        "decoration-from-font",
        "decoration-solid",
        "underline-offset-auto",
    ] {
        assert_eq!(
            lines(&format!("underline {class}")),
            lines("underline"),
            "{class}"
        );
    }
    // Not thinner than a line that a printer can show.
    assert_eq!(lines("underline decoration-0")[0].1, 0.25);
}

#[test]
fn double_lines_are_a_pixel_apart() {
    let [first, second] = lines("underline decoration-double decoration-[2pt]")[..] else {
        panic!("two lines");
    };
    assert_eq!(second, (first.0 + 2.75, 2.0));
    let [first, second] = lines("overline decoration-double decoration-[2pt]")[..] else {
        panic!("two lines");
    };
    assert_eq!(second, (first.0 - 2.75, 2.0));
}

#[test]
fn dots_dashes_and_waves_are_strokes() {
    let page_with = |style: &str| {
        page(&text(&format!(
            "underline decoration-[2pt] underline-offset-[4pt] {style}"
        )))
    };
    for (style, cap) in [
        ("decoration-dotted", LineCap::Round),
        ("decoration-dashed", LineCap::Butt),
    ] {
        let page = page_with(style);
        let strokes = strokes(&page);
        let [stroke] = strokes[..] else {
            panic!("one stroke");
        };
        assert_eq!((stroke.width, stroke.cap), (2.0, cap), "{style}");
        assert!(stroke.dash.is_some(), "{style}");
        let [Segment::MoveTo(_, y), Segment::LineTo(_, end)] = stroke.path.segments[..] else {
            panic!("a straight line");
        };
        let middle = baseline(&page) + 5.0;
        assert!((y - middle).abs() < 0.01 && y == end, "{style}");
    }
    let page = page_with("decoration-wavy");
    let width = page.glyph_runs().next().expect("a run").x;
    let strokes = strokes(&page);
    let [stroke] = strokes[..] else {
        panic!("one stroke");
    };
    assert!(stroke.dash.is_none());
    // Its axis is a thickness and a pixel below the line, and it starts
    // downwards.
    let axis = baseline(&page) + 4.0 + 2.75;
    let mut at = f32::NAN;
    for (index, segment) in stroke.path.segments.iter().enumerate() {
        match *segment {
            Segment::MoveTo(x, y) if index == 0 => {
                assert!((x - width).abs() < 0.01 && (y - axis).abs() < 0.01);
                at = x;
            }
            Segment::CubicTo(_, first, _, second, x, _) => {
                assert!(first > axis && x > at);
                assert!(second < first);
                at = x;
            }
            _ => panic!("unexpected segment"),
        }
    }
    let plain = self::page(&text("underline"));
    let end = rects(&plain)[0];
    assert!(
        (at - (end.x + end.width)).abs() < 0.02,
        "ends with the text"
    );
}

#[test]
fn styled_underlines_are_below_the_glyphs() {
    for (class, expected) in [
        ("underline", "tu"),
        ("overline", "tu"),
        ("line-through", "tu"),
        ("underline decoration-2", "ut"),
        ("underline decoration-dotted", "ut"),
        ("underline underline-offset-2", "ut"),
        ("overline decoration-2", "ut"),
        ("line-through decoration-2", "tu"),
        ("line-through decoration-wavy", "tu"),
        ("underline decoration-double", "uut"),
    ] {
        assert_eq!(order(&page(&text(class))), expected, "{class}");
        let inline = format!(
            r#"{{"t":"text","text":[{{"t":"span","className":"{class}","text":"Lines"}}]}}"#
        );
        assert_eq!(order(&page(&inline)), expected, "{class} in a text");
    }
}

#[test]
fn a_line_goes_on_through_words_of_other_styles() {
    let page = page(
        r#"{"t":"text","className":"text-[20pt] underline decoration-dashed decoration-[#ff0000]","text":["one ",{"t":"span","className":"font-bold text-[30pt] decoration-dotted","text":"two"}," three"]}"#,
    );
    let strokes = strokes(&page);
    let [stroke] = strokes[..] else {
        panic!("one line under all words: {}", strokes.len());
    };
    let [Segment::MoveTo(start, _), Segment::LineTo(end, _)] = stroke.path.segments[..] else {
        panic!("a straight line");
    };
    // As thick as under the small words.
    let small = self::page(&text("underline decoration-dashed"));
    assert_eq!(stroke.width, self::strokes(&small)[0].width);
    let last = page.glyph_runs().last().expect("a run");
    assert!(start < 1.0 && end > last.x + 20.0);
    assert_eq!(stroke.fill.r, 1.0);
}

#[test]
fn a_nested_line_has_its_own_style() {
    let page = page(
        r#"{"t":"text","className":"text-[20pt] underline decoration-2 underline-offset-8","text":["one ",{"t":"span","className":"underline decoration-wavy","text":"two"}]}"#,
    );
    // The offset is inherited, the thickness is not.
    assert_eq!(rects(&page).len(), 1);
    let strokes = strokes(&page);
    let [wave] = strokes[..] else {
        panic!("one wave");
    };
    assert!(wave.width < 1.5);
    let Segment::MoveTo(_, axis) = wave.path.segments[0] else {
        panic!("a start");
    };
    let expected = baseline(&page) + 6.0 + wave.width + 0.75;
    assert!((axis - expected).abs() < 0.01, "{axis}, {expected}");
}

#[test]
fn a_line_goes_on_through_words_in_other_fonts() {
    let fonts = FontSet::new(
        0,
        0,
        font_registry([
            "web/src/fonts/NotoSans-Regular.ttf",
            "fixtures/fonts/OpenSans-Variable-Subset.ttf",
        ]),
    );
    let page = |font: &str| {
        let text = format!(
            r#"{{"t":"text","className":"text-[20pt] underline decoration-dashed","text":["Sans ",{{"t":"span","className":"{font}","text":"Sans"}}," Sans"]}}"#
        );
        prepared_with(&format!("{PAGE}{text}]}}]}}"), &fonts)
            .pages
            .remove(0)
    };
    let (same, other) = (page(""), page("font-['Open_Sans']"));
    let used: Vec<_> = other.glyph_runs().map(|run| run.font.id).collect();
    assert!(used.iter().any(|font| *font != used[0]), "two fonts");
    let (same, other) = (strokes(&same), strokes(&other));
    assert_eq!((same.len(), other.len()), (1, 1));
    assert_eq!(other[0].width, same[0].width);
}

#[test]
fn a_line_of_another_size_does_not_replace_the_one_around_it() {
    let nested = |size: &str| {
        let page = page(&format!(
            r#"{{"t":"text","className":"text-[20pt] underline decoration-dashed","text":["one ",{{"t":"span","className":"{size} underline decoration-dashed","text":"two"}}," three"]}}"#
        ));
        strokes(&page).len()
    };
    // The outer line goes on below the larger word, which has its own.
    assert_eq!(nested("text-[40pt]"), 2);
    assert_eq!(nested(""), 1, "one line in the same place");
}

#[test]
fn every_line_of_a_paragraph_gets_its_own() {
    let paragraph = r#"{"t":"text","className":"w-[60pt] text-[20pt] underline decoration-wavy","text":"One two three four"}"#;
    let ltr = page(paragraph);
    let lines = ltr.glyph_runs().count();
    assert!(lines > 1);
    assert_eq!(strokes(&ltr).len(), lines);
    let box_ = view("w-[60pt]", &[paragraph.to_owned()]);
    let rtl = page(&box_.replacen('{', r#"{"dir":"rtl","#, 1));
    let starts = |page: &DisplayPage| -> Vec<f32> {
        strokes(page)
            .iter()
            .map(|stroke| match stroke.path.segments[0] {
                Segment::MoveTo(x, _) => x,
                _ => panic!("a start"),
            })
            .collect()
    };
    assert!(starts(&ltr).iter().all(|&x| x == 0.0));
    assert!(starts(&rtl).iter().any(|&x| x > 0.0));
}

#[test]
fn waves_do_not_grow_without_text() {
    for tracking in ["1000pt", "1000000pt", "1e30pt", "1e38pt"] {
        let page = page(&text(&format!(
            "whitespace-nowrap underline decoration-wavy tracking-[{tracking}]"
        )));
        for stroke in strokes(&page) {
            assert!(stroke.path.segments.len() < 200, "{tracking}");
        }
    }
    // A usual line has as many waves as it needs.
    let page = page(&text("underline decoration-wavy tracking-[60pt]"));
    let stroke = strokes(&page)[0];
    let Segment::CubicTo(.., end, _) = stroke.path.segments[1] else {
        panic!("a wave");
    };
    assert!((end - 4.0 * (stroke.width + 0.75)).abs() < 0.01);
}

#[test]
fn thousands_of_spans_in_one_line_keep_their_lines() {
    let spans: Vec<_> = (0..20_000)
        .map(|index| {
            let class = format!("underline decoration-2 decoration-[#{:06x}]", index % 5_000);
            format!(r#"{{"t":"span","className":"{class}","text":"a "}}"#)
        })
        .collect();
    let page = page(&format!(
        r#"{{"t":"text","className":"whitespace-nowrap","text":[{}]}}"#,
        spans.join(",")
    ));
    assert_eq!(rects(&page).len(), 20_000);
}

#[test]
fn styled_lines_are_artifacts() {
    let list = prepared(
        r#"{"v":1,"tagged":true,"meta":{"lang":"en"},"pages":[{"children":[
            {"t":"text","className":"underline decoration-2","text":"One"},
            {"t":"text","text":["Two ",{"t":"span","className":"underline decoration-wavy","text":"three"}]}]}]}"#,
    );
    let page = &list.pages[0];
    for (index, item) in page.items.iter().enumerate() {
        let mark = page.marks.iter().rfind(|span| span.start <= index);
        let is_artifact = mark.map(|span| span.mark) == Some(Mark::Artifact(ArtifactKind::Layout));
        assert_eq!(is_artifact, !matches!(item, DisplayItem::Glyphs(_)));
    }
    assert_eq!(order(page), "utu".to_owned() + "tt");
}
