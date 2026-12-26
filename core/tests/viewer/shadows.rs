//! Shadows and rings in both viewers: the engine's own pages and the same
//! pages read from the PDF.

use rentnerpdf::viewer::{Document, LayoutDocument};
use rentnerpdf::{Engine, EngineOptions, RenderInput};

use crate::pixel;

fn font() -> Vec<u8> {
    include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf").to_vec()
}

/// A page of 100 by 80 points with a box of 60 by 40 points in the middle in
/// both viewers.
fn open(classes: &str) -> (LayoutDocument, Document) {
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":100,"height":80}},"children":[{{"t":"view","className":"mt-[20pt] ml-[20pt] h-[40pt] w-[60pt] {classes}"}}]}}]}}"#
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

/// Red, green and blue at points given in points; both viewers may be `slack`
/// away.
#[track_caller]
fn assert_colors(classes: &str, slack: u8, expected: &[((f64, f64), [u8; 3])]) {
    let (layout, pdf) = open(classes);
    for scale in [1.0, 2.0] {
        let frames = [
            layout.render_page(0, scale, None).unwrap(),
            pdf.render_page(0, scale, None).unwrap(),
        ];
        for (name, frame) in ["layout", "PDF"].iter().zip(&frames) {
            for &((x, y), expected) in expected {
                let actual = pixel(frame, (x * scale) as u32, (y * scale) as u32);
                let is_near = actual
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| a.abs_diff(b) <= slack);
                assert!(
                    is_near,
                    "{name} at {x}, {y} and {scale}: {actual:?} instead of {expected:?}"
                );
            }
        }
    }
}

/// The largest and the mean difference of a color channel between both
/// viewers.
fn difference(classes: &str) -> (u8, f64) {
    let (layout, pdf) = open(classes);
    let [a, b] = [
        layout.render_page(0, 2.0, None).unwrap(),
        pdf.render_page(0, 2.0, None).unwrap(),
    ];
    let mut largest = 0;
    let mut sum = 0.0;
    for (x, y) in (0..a.height()).flat_map(|y| (0..a.width()).map(move |x| (x, y))) {
        for (a, b) in pixel(&a, x, y).into_iter().zip(pixel(&b, x, y)) {
            largest = largest.max(a.abs_diff(b));
            sum += f64::from(a.abs_diff(b));
        }
    }
    (largest, sum / f64::from(a.height() * a.width() * 4))
}

const WHITE: [u8; 3] = [255; 3];
const RED: [u8; 3] = [255, 0, 0];

#[test]
fn a_soft_shadow_fades_around_the_box() {
    // The blur has a deviation of 5 points; half of it is at the edge.
    assert_colors(
        "shadow-[0_0_10pt_black]",
        14,
        &[
            // Not in the box, although it has no background.
            ((50.5, 40.5), WHITE),
            ((21.5, 40.5), WHITE),
            // One deviation outside, then two of them.
            ((14.5, 40.5), [220; 3]),
            ((50.5, 65.0), [214; 3]),
            ((9.5, 40.5), [250; 3]),
            ((2.0, 2.0), WHITE),
        ],
    );
    // Moved, colored and faded; the background hides the rest.
    assert_colors(
        "bg-[#00ff00] shadow-[10pt_0_4pt_#ff000080]",
        6,
        &[
            ((50.0, 40.0), [0, 255, 0]),
            ((79.0, 40.0), [0, 255, 0]),
            ((82.0, 40.0), [255, 127, 127]),
            ((18.0, 40.0), WHITE),
        ],
    );
}

#[test]
fn an_inset_shadow_fades_into_the_box() {
    assert_colors(
        "inset-shadow-[0_0_10pt_black]",
        14,
        &[
            ((18.0, 40.0), WHITE),
            ((50.0, 40.0), WHITE),
            ((25.5, 40.5), [220; 3]),
            ((30.5, 40.5), [250; 3]),
        ],
    );
}

#[test]
fn rings_and_sharp_shadows_have_edges() {
    assert_colors(
        "rounded-[10pt] ring-[4pt] ring-[#ff0000] inset-ring-[4pt] inset-ring-[#0000ff]",
        0,
        &[
            ((18.0, 40.0), RED),
            ((22.0, 40.0), [0, 0, 255]),
            ((14.0, 40.0), WHITE),
            ((26.0, 40.0), WHITE),
            // Outside of the round corner.
            ((17.0, 17.0), WHITE),
        ],
    );
    assert_colors(
        "shadow-[6pt_8pt_#ff0000]",
        0,
        &[
            ((83.0, 40.0), RED),
            ((50.0, 64.0), RED),
            ((83.0, 24.0), WHITE),
            ((50.0, 40.0), WHITE),
        ],
    );
}

#[test]
fn both_viewers_draw_the_same_shadows() {
    for (classes, most) in [
        ("rounded-[8pt] bg-white shadow-xl", 6),
        ("shadow-[0_0_12pt_black]", 24),
        ("rounded-full shadow-[3pt_2pt_6pt_2pt_black]", 40),
        ("rounded-[12pt] inset-shadow-[0_2pt_8pt_2pt_black]", 24),
        // Large corners compared to the blur.
        ("rounded-full shadow-[0_0_1.5pt_2pt_black]", 90),
        ("rotate-12 shadow-[0_0_10pt_black]", 24),
        (
            "skew-x-12 rounded-[8pt] opacity-50 shadow-[0_4pt_8pt_#ff0000]",
            16,
        ),
    ] {
        let (largest, mean) = difference(classes);
        assert!(
            largest <= most && mean < 1.0,
            "{classes}: {largest}, {mean}"
        );
    }
}

#[test]
fn many_shadows_fit_into_the_drawing_budget() {
    let cards =
        r#"{"t":"view","className":"m-[4pt] h-[24pt] w-[60pt] rounded-[6pt] bg-white shadow-lg"},"#;
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":"A4","children":[{{"t":"view","className":"flex flex-wrap","children":[{}{{"t":"view"}}]}}]}}]}}"#,
        cards.repeat(150)
    );
    let layout = LayoutDocument::open(json.as_bytes().to_vec(), vec![font()], vec![]).unwrap();
    layout.render_page(0, 3.0, None).unwrap();
    let engine = Engine::new(EngineOptions {
        default_fonts: vec![font()],
        ..EngineOptions::default()
    })
    .unwrap();
    let pdf = engine.render(RenderInput::new(json.as_bytes())).unwrap();
    Document::open(pdf)
        .unwrap()
        .render_page(0, 3.0, None)
        .unwrap();
}
