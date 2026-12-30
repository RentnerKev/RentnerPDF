#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "test code asserts invariants"
)]

mod list;

use std::fmt::Write as _;

use list::{List, Op};

use crate::{Engine, EngineOptions, ErrorCode, RenderInput};

use super::{PREVIEW_VERSION, PreviewRequest};

const NOTO: &[u8] = include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf");

fn engine(fonts: &[&[u8]]) -> Engine {
    Engine::new(EngineOptions {
        default_fonts: fonts.iter().map(|font| font.to_vec()).collect(),
        ..EngineOptions::default()
    })
    .expect("an engine")
}

/// A document with one page per entry of `pages`, each 200 by 100 points.
fn document(pages: &[&str]) -> String {
    let pages = pages
        .iter()
        .map(|children| {
            format!(r#"{{"size":{{"width":200,"height":100}},"children":[{children}]}}"#)
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(r#"{{"v":1,"pages":[{pages}]}}"#)
}

fn list(engine: &Engine, json: &str, request: &PreviewRequest) -> List {
    let bytes = engine
        .draw_list(RenderInput::new(json.as_bytes()), &[], request)
        .expect("a layout")
        .expect("a draw list");
    List::read(&bytes)
}

/// The request of a client that shows every page of `list`.
fn holding(list: &List) -> PreviewRequest {
    let mut request = PreviewRequest {
        known_outline: list.outline_hash,
        known_pages: list.pages.iter().map(|page| page.hash).collect(),
        known_resources: list.resources.iter().map(|(hash, ..)| *hash).collect(),
        ..PreviewRequest::default()
    };
    for (key, glyphs) in &list.fonts {
        let known = request.known_glyphs.entry(*key).or_default();
        known.extend(glyphs.iter().copied());
    }
    request
}

#[test]
fn truncated_text_shows_its_ellipsis() {
    let engine = engine(&[NOTO]);
    let name = "Stainless steel hexagon head screw with washer";
    let json = document(&[
        &format!(r#"{{"t":"text","text":"{name}","className":"truncate w-[80pt]"}}"#),
        &format!(
            r#"{{"t":"table","columns":[{{"width":80}},{{"width":"1fr"}}],"cellClassName":"line-clamp-1",
                "children":[{{"t":"row","children":[{{"t":"cell","children":[{{"t":"text","text":"{name}"}}]}},{{"t":"cell"}}]}}]}}"#
        ),
    ]);
    let list = list(&engine, &json, &PreviewRequest::default());
    assert_eq!(list.pages.len(), 2);
    for page in &list.pages {
        let text = page.text();
        let kept = text.strip_suffix('…').expect("an ellipsis");
        assert!(name.starts_with(kept) && !kept.is_empty(), "{text:?}");
    }
}

#[test]
fn a_faded_box_is_one_layer_around_its_content() {
    let engine = engine(&[NOTO]);
    let json = document(&[
        r#"{"t":"view","className":"bg-red-500 opacity-50","children":[{"t":"text","text":"in"}]},{"t":"text","text":"out"}"#,
    ]);
    let list = list(&engine, &json, &PreviewRequest::default());
    let content = list.pages[0].content.as_ref().expect("a page");
    let shown: String = content
        .ops
        .iter()
        .map(|op| match op {
            Op::Push => "(",
            Op::Pop => ")",
            Op::Rect => "#",
            Op::Glyphs { text, .. } => text,
            _ => "?",
        })
        .collect();
    assert_eq!(shown, "(#in)out");
}

#[test]
fn a_transformed_box_says_where_its_text_and_elements_are() {
    let engine = engine(&[NOTO]);
    let boxed = |class: &str| {
        let json = document(&[&format!(
            r#"{{"t":"text","text":"out"}},{{"t":"text","id":"box","className":"absolute top-[40pt] left-[50pt] h-[20pt] w-[100pt] {class}","text":"in"}}"#
        )]);
        let list = list(&engine, &json, &PreviewRequest::default());
        let content = list.pages[0].content.as_ref().expect("a page");
        let areas: Vec<_> = content
            .ops
            .iter()
            .filter_map(|op| match op {
                Op::Glyphs { area, .. } => Some(*area),
                _ => None,
            })
            .collect();
        let pushes = content.ops.iter().filter(|op| **op == Op::Push).count();
        (pushes, areas, content.elements[0].clone())
    };
    let (pushes, areas, element) = boxed("");
    assert_eq!((pushes, areas.as_slice()), (0, &[None, None][..]));
    assert_eq!(element.rect, [50.0, 40.0, 100.0, 20.0]);
    assert_eq!(element.shape, None);

    // The rectangle around a quarter turn is the element itself.
    let (pushes, areas, element) = boxed("rotate-90");
    assert_eq!((pushes, areas[0]), (1, None));
    let [left, top, .., angle] = areas[1].expect("a place");
    assert!((left - 110.0).abs() < 5.0 && top.abs() < 1e-3 && angle == 90.0);
    assert_eq!(element.rect, [90.0, 0.0, 20.0, 100.0]);
    assert_eq!(element.shape, None);

    // Only the middle of the page is in the turned element.
    let (.., element) = boxed("rotate-45");
    let [a, b, c, d, e, f] = element.shape.expect("a shape");
    let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
        .map(|(x, y)| (a * x + c * y + e, b * x + d * y + f));
    let left = corners.iter().map(|(x, _)| *x).fold(f32::MAX, f32::min);
    let top = corners.iter().map(|(_, y)| *y).fold(f32::MAX, f32::min);
    assert!((left - element.rect[0]).abs() < 1e-3, "{element:?}");
    assert!((top - element.rect[1]).abs() < 1e-3, "{element:?}");
}

#[test]
fn gradients_fill_the_outline_of_their_box() {
    let engine = engine(&[NOTO]);
    let json = document(&[
        r#"{"t":"view","className":"h-10 rounded bg-linear-to-r from-red-500 to-blue-500"},{"t":"view","className":"h-10 bg-white bg-conic from-red-500 to-transparent"}"#,
    ]);
    let list = list(&engine, &json, &PreviewRequest::default());
    let content = list.pages[0].content.as_ref().expect("a page");
    let shown: Vec<&str> = content
        .ops
        .iter()
        .map(|op| match op {
            Op::Gradient(0) => "linear",
            Op::Gradient(2) => "conic",
            Op::Rect => "rect",
            _ => "other",
        })
        .collect();
    assert_eq!(shown, ["linear", "rect", "conic"]);
}

#[test]
fn soft_shadows_are_blurred_by_the_browser() {
    let engine = engine(&[NOTO]);
    let json = document(&[
        r#"{"t":"view","className":"h-10 bg-white shadow-[0_0_8pt] inset-shadow-[0_0_4pt] ring-2"}"#,
    ]);
    let list = list(&engine, &json, &PreviewRequest::default());
    let content = list.pages[0].content.as_ref().expect("a page");
    // The shadow, the ring, the background and what is inside of the box.
    assert_eq!(
        content.ops,
        [Op::Shadow(4.0), Op::Rect, Op::Rect, Op::Shadow(2.0)]
    );
}

#[test]
fn the_list_is_deterministic_and_holds_only_the_requested_pages() {
    let engine = engine(&[NOTO]);
    let json = document(&[
        r#"{"t":"text","text":"first"}"#,
        r#"{"t":"text","text":"second"}"#,
        r#"{"t":"text","text":"third"}"#,
    ]);
    let all = list(&engine, &json, &PreviewRequest::default());
    assert_eq!(all.sizes, [(3, 200.0, 100.0)]);
    assert_eq!(all, list(&engine, &json, &PreviewRequest::default()));
    let texts = |list: &List| -> Vec<String> { list.pages.iter().map(list::Page::text).collect() };
    assert_eq!(texts(&all), ["first", "second", "third"]);

    let one = PreviewRequest {
        first_page: 1,
        max_pages: 1,
        ..PreviewRequest::default()
    };
    let second = list(&engine, &json, &one);
    assert_eq!(
        (second.pages[0].index, texts(&second)),
        (1, vec!["second".to_owned()])
    );
    // Every page keeps its size, so a client can reserve the space.
    assert_eq!(second.sizes, all.sizes);
    assert_eq!(second.pages[0].hash, all.pages[1].hash);
}

#[test]
fn an_edit_transfers_only_the_changed_page_and_new_glyphs() {
    let engine = engine(&[NOTO]);
    let text = |text: &str| format!(r#"{{"t":"text","text":"{text}"}}"#);
    let before = document(&[&text("abc"), &text("same")]);
    let shown = list(&engine, &before, &PreviewRequest::default());
    let request = holding(&shown);

    let unchanged = list(&engine, &before, &request);
    assert!(unchanged.pages.iter().all(|page| page.content.is_none()));
    assert!(unchanged.fonts.is_empty() && unchanged.outline.is_none());

    let edited = list(
        &engine,
        &document(&[&text("abcX"), &text("same")]),
        &request,
    );
    assert_eq!(edited.pages[0].text(), "abcX");
    assert!(edited.pages[1].content.is_none());
    assert_eq!(edited.fonts.len(), 1);
    assert_eq!(edited.fonts[0].1.len(), 1, "only the outline of X is new");
}

#[test]
fn pages_report_their_elements_links_and_outline() {
    let engine = engine(&[NOTO]);
    let rows: String = (0..12).fold(String::new(), |mut rows, _| {
        let _ = write!(
            rows,
            r#"{{"t":"text","text":"line","style":{{"height":20}}}},"#
        );
        rows
    });
    let json = document(&[
        &format!(
            r##"{{"t":"view","id":"long","dataset":{{"field":"items","line-item":"3"}},"children":[{}]}},
            {{"t":"view","href":"#end","children":[{{"t":"text","text":"go"}}]}},
            {{"t":"text","text":["plain ",{{"t":"span","text":"inline","dataset":{{"field":"name"}}}}]}},
            {{"t":"text","text":["plain ",{{"t":"span","className":"py-[10pt]","text":"inline","dataset":{{"field":"label"}}}}]}},
            {{"t":"table","children":[{{"t":"row","dataset":{{"row":"1"}},"children":[
                {{"t":"cell","dataset":{{"cell":"a"}},"children":[{{"t":"text","text":"A"}}]}},
                {{"t":"cell","children":[{{"t":"text","text":"B"}}]}}]}}]}}"##,
            rows.trim_end_matches(',')
        ),
        r#"{"t":"text","id":"end","role":"h1","text":"The end"}"#,
    ]);
    let all = list(&engine, &json, &PreviewRequest::default());
    let elements = |page: &list::Page| page.content.as_ref().expect("content").elements.clone();
    let first = elements(&all.pages[0]);
    assert_eq!(first[0].id.as_deref(), Some("long"));
    assert_eq!(
        first[0].dataset,
        [
            ("field".to_owned(), "items".to_owned()),
            ("line-item".to_owned(), "3".to_owned())
        ]
    );
    // The element continues on the next pages.
    let second = elements(&all.pages[1]);
    assert_eq!(second[0].id.as_deref(), Some("long"));
    let find = |name: &str, value: &str| {
        all.pages.iter().flat_map(elements).find(|element| {
            element
                .dataset
                .iter()
                .any(|(key, text)| key == name && text == value)
        })
    };
    let inline = find("field", "name").expect("the inline element");
    assert!(inline.rect[0] > 20.0 && inline.rect[2] < 60.0, "{inline:?}");
    let label = find("field", "label").expect("the label");
    assert!(
        (label.rect[3] - inline.rect[3] - 20.0).abs() < 8.0,
        "{label:?}"
    );
    let (row, cell) = (
        find("row", "1").expect("the row"),
        find("cell", "a").expect("the cell"),
    );
    assert!((row.rect[2] - 200.0).abs() < 0.01 && cell.rect[2] < row.rect[2]);

    let last = all.pages.len() - 1;
    let links: Vec<_> = all
        .pages
        .iter()
        .flat_map(|page| page.content.as_ref().expect("content").links.clone())
        .collect();
    assert_eq!(links, [list::Link::Page(last)]);
    let outline = all.outline.expect("an outline");
    assert_eq!(outline, [("The end".to_owned(), 1, last)]);
}

#[test]
fn data_attributes_never_reach_the_pdf() {
    let engine = engine(&[NOTO]);
    let text = |dataset: &str| document(&[&format!(r#"{{"t":"text","text":"a"{dataset}}}"#)]);
    let render = |json: String| {
        engine
            .render(RenderInput::new(json.as_bytes()))
            .expect("a PDF")
    };
    assert_eq!(
        render(text(r#","dataset":{"field":"secret"}"#)),
        render(text(""))
    );
}

#[test]
fn form_fields_have_their_appearance_and_values() {
    let engine = engine(&[NOTO]);
    let json = r#"{"v":1,"pages":[{"size":{"width":200,"height":100},"children":[]}],"formFields":[
        {"type":"text","name":"who","label":"Name","page":1,"rect":{"x":10,"y":10,"width":80,"height":16},"value":"Ada"},
        {"type":"checkbox","name":"ok","label":"Agreed","page":1,"rect":{"x":10,"y":40,"width":12,"height":12},"checked":true}]}"#;
    let page = &list(&engine, json, &PreviewRequest::default()).pages[0];
    let content = page.content.as_ref().expect("content");
    assert_eq!(
        content.fields,
        [
            ("who".to_owned(), "Ada".to_owned()),
            ("ok".to_owned(), "1".to_owned())
        ]
    );
    assert_eq!(page.text(), "Ada");
    let strokes = content
        .ops
        .iter()
        .filter(|op| matches!(op, Op::Stroke))
        .count();
    assert_eq!(strokes, 3, "two frames and the tick");

    let missing = json.replace(
        r#""page":1,"rect":{"x":10,"y":40"#,
        r#""page":9,"rect":{"x":10,"y":40"#,
    );
    let error = engine
        .draw_list(
            RenderInput::new(missing.as_bytes()),
            &[],
            &PreviewRequest::default(),
        )
        .expect_err("the page is missing");
    assert_eq!(error.path(), Some("formFields[1].page"));
}

#[test]
fn fields_of_the_layout_are_drawn_and_only_the_named_kinds_are_listed() {
    let engine = engine(&[NOTO]);
    let fields = [
        r#"{"t":"view","field":{"type":"radio","name":"pay","label":"Invoice","value":"invoice","checked":true}}"#,
        r#"{"t":"view","field":{"type":"radio","name":"pay","label":"Debit","value":"debit"}}"#,
        r#"{"t":"view","field":{"type":"text","name":"pin","label":"PIN","value":"1234","password":true}}"#,
        r#"{"t":"view","field":{"type":"select","name":"country","label":"Country","options":[{"value":"DE","label":"Germany"}],"value":"DE"}}"#,
        r#"{"t":"view","className":"p-0","field":{"type":"button","name":"reset","label":"Reset","action":"reset"},"children":[{"t":"text","text":"Clear"}]}"#,
    ];
    let json = document(&[&fields.join(",")]);
    let page = &list(&engine, &json, &PreviewRequest::default()).pages[0];
    let content = page.content.as_ref().expect("content");
    assert_eq!(
        content.fields,
        [
            ("pay".to_owned(), "1".to_owned()),
            ("pay".to_owned(), "0".to_owned())
        ]
    );
    let text = page.text();
    assert!(
        text.contains("Clear") && text.contains("••••Germany"),
        "{text}"
    );
    assert!(!text.contains("1234"));
}

#[test]
fn color_glyphs_are_shared_graphics_for_every_font_format() {
    let fonts: [(&str, &[u8]); 4] = [
        (
            "COLR",
            include_bytes!("../../../fixtures/fonts/NotoColorEmoji-COLRv1-Subset.ttf"),
        ),
        (
            "SVG",
            include_bytes!("../../../fixtures/fonts/NotoEmoji-SVG-Subset.ttf"),
        ),
        (
            "sbix",
            include_bytes!("../../../fixtures/fonts/NotoEmoji-sbix-Subset.ttf"),
        ),
        (
            "CBDT",
            include_bytes!("../../../fixtures/fonts/NotoColorEmoji-CBDT-Subset.ttf"),
        ),
    ];
    for (format, font) in fonts {
        let json = document(&["{\"t\":\"text\",\"text\":\"\u{1f680} \u{1f680} \u{1f389}\"}"]);
        let all = list(&engine(&[NOTO, font]), &json, &PreviewRequest::default());
        let content = all.pages[0].content.as_ref().expect("content");
        let drawn: Vec<usize> = content
            .ops
            .iter()
            .filter_map(|op| match op {
                Op::Resource(index) => Some(*index),
                _ => None,
            })
            .collect();
        assert_eq!(drawn, [0, 0, 1], "{format}");
        let text = all.pages[0].text();
        assert_eq!(text, "\u{1f680} \u{1f680} \u{1f389}", "{format}");
        for (hash, kind, bytes) in &all.resources {
            assert!(content.resources.contains(hash));
            assert_eq!(*kind, 2, "{format}");
            let (size, ops) = list::graphic(bytes);
            assert!(size.0 > 0.0 && size.1 > 0.0);
            let found = match format {
                "COLR" | "SVG" => ops.contains(&Op::Fill),
                _ => ops.contains(&Op::Picture),
            };
            assert!(found, "{format}: {ops:?}");
        }
    }
}

#[test]
fn a_letterhead_is_drawn_once_below_its_pages() {
    let letterhead = include_bytes!("../../../fixtures/pdf/letterhead.pdf").to_vec();
    let json = br#"{"v":1,"pages":[{"letterhead":{"asset":0},"children":[
        {"t":"text","text":"one"},{"t":"text","text":"two","className":"break-before-page"}]}]}"#;
    let bytes = engine(&[NOTO])
        .draw_list(
            RenderInput::new(json),
            std::slice::from_ref(&letterhead),
            &PreviewRequest::default(),
        )
        .expect("a layout")
        .expect("a draw list");
    let all = List::read(&bytes);
    assert_eq!(all.pages.len(), 2);
    assert_eq!(all.resources.len(), 1, "one page of the letterhead");
    let (hash, kind, file) = &all.resources[0];
    if cfg!(feature = "viewer") {
        assert!(*kind == 4 && file.starts_with(b"\x89PNG"));
    } else {
        assert!(*kind == 3 && file.ends_with(&letterhead));
    }
    for page in &all.pages {
        let content = page.content.as_ref().expect("content");
        assert_eq!(content.resources, [*hash]);
        let first = content
            .ops
            .iter()
            .find(|op| !matches!(op, Op::Push | Op::Pop));
        assert_eq!(first, Some(&Op::Resource(0)));
    }
}

#[cfg(feature = "viewer")]
#[test]
fn a_large_letterhead_gets_fewer_pixels_instead_of_the_pdf() {
    let engine = engine(&[NOTO]);
    let poster = r#"{"v":1,"pages":[{"size":{"width":3000,"height":4000},"children":[]}]}"#;
    let letterhead = engine.render(poster.as_bytes()).expect("a PDF");
    let file = super::raster::letterhead(&letterhead, 0, 4.0).expect("a picture");
    let side = |offset: usize| {
        let bytes = file[offset..offset + 4].try_into().expect("four bytes");
        u32::from_be_bytes(bytes)
    };
    assert_eq!((side(16), side(20)), (3465, 4619));
}

#[test]
fn an_svg_image_is_a_graphic_with_selectable_text() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="40">
        <defs><linearGradient id="g"><stop stop-color="red"/><stop offset="1"/></linearGradient></defs>
        <rect width="100" height="10" fill="url(#g)"/>
        <text x="4" y="30" font-size="12">Chart</text></svg>"#;
    let json = document(&[r#"{"t":"svg","asset":0}"#]);
    let bytes = engine(&[NOTO])
        .draw_list(
            RenderInput::new(json.as_bytes()),
            &[svg.to_vec()],
            &PreviewRequest::default(),
        )
        .expect("a layout")
        .expect("a draw list");
    let all = List::read(&bytes);
    let content = all.pages[0].content.as_ref().expect("content");
    assert_eq!(content.texts, ["Chart"]);
    let (size, ops) = list::graphic(&all.resources[0].2);
    assert_eq!(size, (100.0, 40.0));
    assert!(ops.contains(&Op::Gradient(0)), "{ops:?}");
}

#[test]
fn a_repeated_background_is_one_operation() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
        <text x="4" y="15" font-size="12">Mark</text></svg>"#;
    let json = document(&[concat!(
        r#"{"t":"view","background":0,"className":"w-[100pt] h-[50pt]"},"#,
        r#"{"t":"view","background":0,"className":"w-[100pt] h-[50pt] bg-cover"}"#,
    )]);
    let bytes = engine(&[NOTO])
        .draw_list(
            RenderInput::new(json.as_bytes()),
            &[svg.to_vec()],
            &PreviewRequest::default(),
        )
        .expect("a layout")
        .expect("a draw list");
    let all = List::read(&bytes);
    assert_eq!(all.resources.len(), 1);
    let content = all.pages[0].content.as_ref().expect("content");
    let images: Vec<_> = content
        .ops
        .iter()
        .filter(|op| matches!(op, Op::Tiles(..) | Op::Resource(_)))
        .collect();
    assert_eq!(images, [&Op::Tiles(0, [30.0, 15.0]), &Op::Resource(0)]);
    // A pattern has no text to select.
    assert_eq!(content.texts, ["Mark"]);
}

#[test]
fn previews_report_the_warnings_of_a_render() {
    let engine = engine(&[NOTO]);
    let json = document(&[
        r#"{"t":"text","className":"pading-4 font-[Missing]","text":"a \u4e00"}"#,
        r#"{"t":"text","className":"pading-4 font-[Missing]","text":"b"}"#,
    ]);
    let expected = engine.render_detailed(&json).expect("renders");
    let codes: Vec<_> = expected
        .warnings
        .iter()
        .map(|warning| warning.code().as_str())
        .collect();
    assert_eq!(
        codes,
        ["UNKNOWN_CLASS", "UNREGISTERED_FONT", "MISSING_GLYPH"]
    );
    for request in ["", "AwAB"] {
        let preview = engine
            .render_preview_detailed(RenderInput::new(json.as_bytes()), request)
            .expect("a preview");
        assert_eq!(preview.warnings, expected.warnings);
        assert_eq!(preview.page_count, expected.page_count);
    }
}

#[test]
fn notes_have_their_text_at_their_icon() {
    let json = document(&[
        r#"{"t":"view","className":"w-[40pt] h-[40pt]","notes":[{"text":"One\r\nTwo"}]}"#,
    ]);
    let list = list(&engine(&[NOTO]), &json, &PreviewRequest::default());
    let content = list.pages[0].content.as_ref().expect("content");
    let [(rect, text)] = content.comments.as_slice() else {
        panic!("one note: {:?}", content.comments);
    };
    assert_eq!((rect[2], rect[3], text.as_str()), (12.0, 12.0, "One\nTwo"));
    assert!(!content.ops.is_empty(), "the icon");
}

#[test]
fn another_version_and_the_pdf_flag_return_the_pdf() {
    let engine = engine(&[NOTO]);
    let json = document(&[r#"{"t":"text","text":"a"}"#]);
    let render = |request: &str| engine.render_preview(RenderInput::new(json.as_bytes()), request);
    assert!(render("").expect("a list").starts_with(b"RPDL"));
    // Version 3 with the flag, then an earlier and a later version.
    assert_eq!(PREVIEW_VERSION, 3);
    for request in ["AwAB", "AgA", "BAA"] {
        assert!(render(request).expect("a PDF").starts_with(b"%PDF"));
    }
    let error = render("AwAA").expect_err("a truncated request");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
}
