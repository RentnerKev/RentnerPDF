//! Images behind boxes in both viewers: the engine's own pages and the same
//! pages read from the PDF.

use rentnerpdf::viewer::{Document, LayoutDocument};
use rentnerpdf::{Engine, EngineOptions, RenderInput};

use crate::pixel;

/// 15 × 15 pt with a red left and a blue right half.
const HALVES: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="10" height="20" fill="#f00"/><rect x="10" width="10" height="20" fill="#00f"/></svg>"##;
/// 30 × 15 pt, which covers squares: its middle half is blue, the rest red.
const COVERS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 20" preserveAspectRatio="xMidYMid slice"><rect width="40" height="20" fill="#f00"/><rect x="10" width="20" height="20" fill="#00f"/></svg>"##;
const PHOTO: &[u8] = include_bytes!("../../../fixtures/images/photo.jpg");
const RGBA: &[u8] = include_bytes!("../../../fixtures/images/rgba.png");

fn assets() -> Vec<Vec<u8>> {
    vec![HALVES.into(), PHOTO.to_vec(), RGBA.to_vec(), COVERS.into()]
}

/// A page with boxes of these classes and assets, in both viewers.
fn open(size: &str, boxes: &[(&str, usize)]) -> (LayoutDocument, Document) {
    let boxes: Vec<String> = boxes
        .iter()
        .map(|(class, asset)| {
            format!(r#"{{"t":"view","className":"{class}","background":{asset}}}"#)
        })
        .collect();
    // Every asset is in use.
    let hidden: Vec<String> = (0..assets().len())
        .map(|asset| format!(r#"{{"t":"view","className":"hidden","background":{asset}}}"#))
        .collect();
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{size},"children":[{},{}]}}]}}"#,
        boxes.join(","),
        hidden.join(",")
    );
    let layout = LayoutDocument::open(json.as_bytes().to_vec(), vec![], assets()).unwrap();
    let engine = Engine::new(EngineOptions::default()).unwrap();
    let input = RenderInput::new(json.as_bytes()).with_assets(assets());
    let pdf = engine.render(input).unwrap();
    (layout, Document::open(pdf).unwrap())
}

/// The pixels of the first page in both viewers.
fn render(size: &str, boxes: &[(&str, usize)], scale: f64) -> [Vec<[u8; 4]>; 2] {
    let (layout, pdf) = open(size, boxes);
    [
        layout.render_page(0, scale, None).unwrap(),
        pdf.render_page(0, scale, None).unwrap(),
    ]
    .map(|frame| {
        (0..frame.height())
            .flat_map(|y| (0..frame.width()).map(move |x| (x, y)))
            .map(|(x, y)| pixel(&frame, x, y))
            .collect()
    })
}

/// Colors of a box 100 pt wide and tall at points given in points.
#[track_caller]
fn assert_colors(class: &str, expected: &[((usize, usize), [u8; 3])]) {
    let class = format!("h-[100pt] w-[100pt] {class}");
    for (viewer, pixels) in render(r#"{"width":100,"height":100}"#, &[(&class, 0)], 1.0)
        .into_iter()
        .enumerate()
    {
        for ((x, y), expected) in expected {
            let actual = pixels[y * 100 + x];
            let is_near = actual
                .iter()
                .zip(expected)
                .all(|(actual, expected)| actual.abs_diff(*expected) <= 3);
            assert!(
                is_near,
                "{class} at {x}, {y} in viewer {viewer}: {actual:?}, not {expected:?}"
            );
        }
    }
}

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const WHITE: [u8; 3] = [255; 3];

#[test]
fn a_repeated_image_continues_in_both_directions() {
    assert_colors(
        "",
        &[
            ((3, 3), RED),
            ((11, 3), BLUE),
            ((18, 40), RED),
            ((26, 97), BLUE),
            ((93, 50), RED),
        ],
    );
    assert_colors(
        "bg-repeat-x bg-bottom-left",
        &[((3, 90), RED), ((26, 98), BLUE), ((3, 80), WHITE)],
    );
    // 40 pt wide images with 20 pt between them.
    assert_colors(
        "bg-repeat-space bg-size-[40pt]",
        &[
            ((10, 10), RED),
            ((30, 10), BLUE),
            ((50, 10), WHITE),
            ((70, 70), RED),
            ((90, 90), BLUE),
            ((90, 50), WHITE),
        ],
    );
}

#[test]
fn a_single_image_covers_its_place() {
    assert_colors("bg-cover", &[((25, 50), RED), ((75, 50), BLUE)]);
    assert_colors(
        "bg-no-repeat bg-center bg-size-[50pt]",
        &[
            ((35, 35), RED),
            ((65, 65), BLUE),
            ((20, 50), WHITE),
            ((80, 50), WHITE),
        ],
    );
    assert_colors(
        "bg-cover rounded-full",
        &[((3, 3), WHITE), ((25, 50), RED), ((97, 97), WHITE)],
    );
}

#[test]
fn a_transform_and_an_opacity_apply_to_the_image() {
    assert_colors(
        "bg-size-[50pt] rotate-90",
        &[((75, 10), RED), ((75, 40), BLUE), ((25, 60), RED)],
    );
    assert_colors("bg-cover opacity-50", &[((25, 50), [255, 127, 127])]);
}

#[test]
fn a_drawing_that_covers_its_image_is_cut_at_the_edges() {
    // Four images of 20 pt with 3.33 pt between them.
    let class = "h-[90pt] w-[90pt] bg-size-[20pt_20pt] bg-repeat-space";
    let boxes = [(class, 3)];
    for (viewer, pixels) in render(r#"{"width":90,"height":90}"#, &boxes, 1.0)
        .into_iter()
        .enumerate()
    {
        for (x, y, expected) in [
            (10, 10, BLUE),
            (1, 1, BLUE),
            (18, 18, BLUE),
            (21, 10, WHITE),
            (34, 34, BLUE),
            (45, 45, WHITE),
            (88, 88, BLUE),
        ] {
            let actual = pixels[y * 90 + x];
            assert_eq!(actual[..3], expected, "{x}, {y} in viewer {viewer}");
        }
    }
}

#[test]
fn both_viewers_draw_the_same_images() {
    let boxes = [
        ("h-[40pt]", 1),
        ("h-[40pt] rounded-[12pt] bg-size-[17pt] bg-center", 1),
        ("h-[40pt] bg-[#ffff00] bg-repeat-round", 2),
        (
            "h-[40pt] border-[4pt] border-black/50 bg-cover bg-center",
            1,
        ),
        ("h-[40pt] bg-size-[7.3pt] opacity-50", 0),
    ];
    let [layout, pdf] = render(r#"{"width":120,"height":200}"#, &boxes, 2.0);
    let far = layout
        .iter()
        .zip(&pdf)
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 40))
        .count();
    // The edges of the images fall on other sides of a pixel.
    assert!(far * 20 < layout.len(), "{far} of {}", layout.len());
}

#[test]
fn tiny_images_behind_a_large_page_fit_into_the_drawing_budget() {
    // The most pixels that the viewer in the browser draws for a page.
    let scale = (6_000_000.0_f64 / (595.28 * 841.89)).sqrt();
    let (layout, pdf) = open(r#""A4""#, &[("h-[280mm] bg-size-[0.3pt]", 1)]);
    layout.render_page(0, scale, None).unwrap();
    pdf.render_page(0, scale, None).unwrap();
}
