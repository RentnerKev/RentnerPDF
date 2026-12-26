//! Transformed boxes in both viewers: the engine's own pages and the same
//! pages read from the PDF.

use rentnerpdf::viewer::{Document, LayoutDocument, PageContent};
use rentnerpdf::{Engine, EngineOptions, RenderInput};

use crate::pixel;

fn font() -> Vec<u8> {
    include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf").to_vec()
}

/// A page of 100 by 100 points in both viewers.
fn open(children: &str) -> (LayoutDocument, Document) {
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":100,"height":100}},"className":"text-[10pt]","children":[{children}]}}]}}"#
    );
    let layout = LayoutDocument::open(json.as_bytes().to_vec(), vec![font()], vec![]).unwrap();
    let engine = Engine::new(EngineOptions {
        default_fonts: vec![font()],
        ..EngineOptions::default()
    })
    .unwrap();
    let pdf = engine.render(RenderInput::new(json.as_bytes())).unwrap();
    (layout, Document::open(pdf).unwrap())
}

fn contents(children: &str) -> [PageContent; 2] {
    let (layout, pdf) = open(children);
    [layout.page_content(0), pdf.page_content(0)].map(Result::unwrap)
}

/// Colors at points given in points.
#[track_caller]
fn assert_colors(children: &str, expected: &[((f64, f64), [u8; 3])]) {
    let (layout, pdf) = open(children);
    for scale in [1.0, 2.0] {
        for frame in [
            layout.render_page(0, scale, None).unwrap(),
            pdf.render_page(0, scale, None).unwrap(),
        ] {
            for &((x, y), expected) in expected {
                let actual = pixel(&frame, (x * scale) as u32, (y * scale) as u32);
                assert_eq!(actual[..3], expected, "at {x}, {y} and {scale}");
            }
        }
    }
}

const WHITE: [u8; 3] = [255; 3];
const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];

#[test]
fn boxes_are_drawn_where_their_transforms_put_them() {
    // 60 by 20 points, then 20 by 60 around the same center.
    assert_colors(
        r#"{"t":"view","className":"mt-[40pt] ml-[20pt] h-[20pt] w-[60pt] rotate-90 bg-[#ff0000]","children":[
            {"t":"view","className":"h-[10pt] w-[10pt] bg-[#0000ff]"}
        ]}"#,
        &[
            ((45.0, 35.0), RED),
            ((55.0, 75.0), RED),
            ((25.0, 50.0), WHITE),
            ((75.0, 50.0), WHITE),
            // The top left corner is now at the top right.
            ((55.0, 25.0), BLUE),
            ((45.0, 25.0), RED),
        ],
    );
    // A transform in another one, both around the top left corner.
    assert_colors(
        r#"{"t":"view","className":"h-[20pt] w-[20pt] origin-top-left scale-200 bg-[#ff0000]","children":[
            {"t":"view","className":"h-[10pt] w-[10pt] origin-top-left translate-x-full skew-x-45 bg-[#0000ff]"}
        ]}"#,
        &[
            ((10.0, 10.0), RED),
            ((35.0, 35.0), RED),
            ((45.0, 35.0), WHITE),
            ((25.0, 2.0), BLUE),
            ((50.0, 17.0), BLUE),
            ((23.0, 17.0), RED),
        ],
    );
    // Clips and opacity turn with their box.
    assert_colors(
        r#"{"t":"view","className":"mt-[40pt] ml-[20pt] h-[20pt] w-[60pt] rotate-90 overflow-hidden opacity-50","children":[
            {"t":"view","className":"h-[90pt] w-[90pt] bg-[#ff0000]"}
        ]}"#,
        &[
            ((50.0, 25.0), [255, 127, 127]),
            ((50.0, 75.0), [255, 127, 127]),
            ((30.0, 50.0), WHITE),
            ((50.0, 85.0), WHITE),
        ],
    );
}

#[test]
fn a_box_without_area_is_invisible() {
    assert_colors(
        r#"{"t":"view","className":"h-[50pt] scale-0 bg-[#ff0000]"},{"t":"view","className":"h-[50pt] bg-[#0000ff]"}"#,
        &[((50.0, 25.0), WHITE), ((50.0, 75.0), BLUE)],
    );
}

/// Where a line of text starts on its baseline, how long it is and its
/// direction, from the area of a viewer that puts `ascent` of the height above
/// the baseline.
fn line(content: &PageContent, text: &str, ascent: f64) -> [f64; 4] {
    let run = content.text.iter().find(|run| run.text.trim() == text);
    let run = run.unwrap();
    let (sin, cos) = run.angle.to_radians().sin_cos();
    let down = run.rect.height() * ascent;
    [
        run.rect.x0 - down * sin,
        run.rect.y0 + down * cos,
        run.rect.width(),
        run.angle.rem_euclid(360.0),
    ]
}

#[test]
fn text_is_selectable_where_it_is_drawn() {
    // The text starts 14 pt below the top of its box and is 33 pt long.
    for (class, expected) in [
        ("", [20.0, 53.9, 33.3, 0.0]),
        ("translate-x-[5pt]", [25.0, 53.9, 33.3, 0.0]),
        ("origin-top-left scale-50", [20.0, 46.9, 16.7, 0.0]),
        ("rotate-90", [46.1, 20.0, 33.3, 90.0]),
        ("-rotate-90", [53.9, 80.0, 33.3, 270.0]),
        ("rotate-180", [80.0, 46.1, 33.3, 180.0]),
        // Mirrored text also runs from its first letter to its last.
        ("-scale-x-100", [80.0, 53.9, 33.3, 180.0]),
        ("-scale-y-100", [20.0, 46.1, 33.3, 0.0]),
    ] {
        let is_mirrored = class.starts_with("-scale");
        let [layout, pdf] = contents(&format!(
            r#"{{"t":"text","text":"First"}},
            {{"t":"view","className":"mt-[25pt] ml-[20pt] h-[20pt] w-[60pt] leading-[20pt] {class}","children":[{{"t":"text","text":"Turned"}}]}},
            {{"t":"text","text":"Last"}}"#
        ));
        // The fonts of the layout have their own ascent and descent.
        for (content, ascent) in [(layout, 1.069 / 1.362), (pdf, 0.8)] {
            let texts: Vec<&str> = content.text.iter().map(|run| run.text.trim()).collect();
            assert_eq!(texts, ["First", "Turned", "Last"], "{class}");
            let ascent = if is_mirrored { 1.0 - ascent } else { ascent };
            let actual = line(&content, "Turned", ascent);
            let is_near = actual
                .iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 0.1);
            assert!(is_near, "{class}: {actual:?} instead of {expected:?}");
        }
    }
}

#[test]
fn links_are_where_their_box_is_drawn() {
    let link = |class: &str| {
        contents(&format!(
            r#"{{"t":"view","href":"https://example.com","className":"mt-[40pt] ml-[20pt] h-[20pt] w-[60pt] {class}"}}"#
        ))
        .map(|content| {
            let rect = content.links.first().unwrap().rect;
            [rect.x0, rect.y0, rect.x1, rect.y1].map(|edge| (edge * 10.0).round() / 10.0)
        })
    };
    assert_eq!(link(""), [[20.0, 40.0, 80.0, 60.0]; 2]);
    assert_eq!(link("rotate-90"), [[40.0, 20.0, 60.0, 80.0]; 2]);
    // The rectangle around the turned box.
    assert_eq!(link("rotate-45"), [[21.7, 21.7, 78.3, 78.3]; 2]);
}
