//! Gradients behind boxes in both viewers: the engine's own pages and the
//! same pages read from the PDF.

use rentnerpdf::viewer::{Document, LayoutDocument};
use rentnerpdf::{Engine, EngineOptions, RenderInput};

use crate::pixel;

/// A page with boxes of these classes.
fn document(size: &str, classes: &[&str]) -> String {
    let boxes: Vec<String> = classes
        .iter()
        .map(|class| format!(r#"{{"t":"view","className":"{class}"}}"#))
        .collect();
    format!(
        r#"{{"v":1,"pages":[{{"size":{size},"children":[{}]}}]}}"#,
        boxes.join(",")
    )
}

/// The document in both viewers.
fn open(json: &str) -> (LayoutDocument, Document) {
    let layout = LayoutDocument::open(json.as_bytes().to_vec(), vec![], vec![]).unwrap();
    let engine = Engine::new(EngineOptions::default()).unwrap();
    let pdf = engine.render(RenderInput::new(json.as_bytes())).unwrap();
    (layout, Document::open(pdf).unwrap())
}

/// The pixels of the first page in both viewers.
fn render(size: &str, classes: &[&str], scale: f64) -> [Vec<[u8; 4]>; 2] {
    let (layout, pdf) = open(&document(size, classes));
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
    for pixels in render(r#"{"width":100,"height":100}"#, &[&class], 1.0) {
        for ((x, y), expected) in expected {
            let actual = pixels[y * 100 + x];
            let is_near = actual
                .iter()
                .zip(expected)
                .all(|(actual, expected)| actual.abs_diff(*expected) <= 3);
            assert!(is_near, "{class} at {x}, {y}: {actual:?}, not {expected:?}");
        }
    }
}

#[test]
fn colors_follow_the_line_the_circle_and_the_angle() {
    assert_colors(
        "bg-linear-to-r/srgb from-[#ff0000] to-[#0000ff]",
        &[
            ((0, 50), [254, 0, 1]),
            ((49, 10), [129, 0, 126]),
            ((99, 90), [1, 0, 254]),
        ],
    );
    assert_colors(
        "bg-radial-[circle_closest-side_in_srgb] from-white to-black",
        &[((50, 50), [251; 3]), ((75, 50), [125; 3]), ((2, 2), [0; 3])],
    );
    // Clockwise from the top: right, bottom, left.
    assert_colors(
        "bg-conic/srgb from-black to-white",
        &[
            ((90, 50), [64; 3]),
            ((50, 90), [127; 3]),
            ((10, 50), [191; 3]),
        ],
    );
    assert_colors(
        "bg-[#00ff00] bg-linear-to-b/srgb from-[#ff0000] to-transparent",
        &[((50, 49), [129, 126, 0]), ((50, 99), [1, 254, 0])],
    );
}

#[test]
fn both_viewers_draw_the_same_gradients() {
    let classes = [
        "h-[40pt] rounded-[12pt] bg-linear-37 from-[#ff8800] via-[#00ff88] to-[#0000ff]",
        "h-[40pt] rounded-full bg-radial-[at_20%_70%] from-white to-[#550088]",
        "h-[40pt] bg-conic-45/longer from-[#ff0000] to-[#ff0000]",
        "h-[40pt] bg-[#ffff00] bg-conic from-[#0000ff] to-transparent",
        "h-[40pt] bg-radial from-[#ff0000]/80 to-[#0000ff]/10 opacity-50",
    ];
    let [layout, pdf] = render(r#"{"width":120,"height":200}"#, &classes, 2.0);
    let far = layout
        .iter()
        .zip(&pdf)
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 4))
        .count();
    // Next to the center of a conic gradient, a pixel holds many colors.
    assert!(far * 1000 < layout.len(), "{far} of {}", layout.len());
}

#[test]
fn a_page_wide_conic_gradient_fits_into_the_drawing_budget() {
    // The most pixels that the viewer in the browser draws for a page.
    let scale = (6_000_000.0_f64 / (595.28 * 841.89)).sqrt();
    let class = "h-[280mm] opacity-50 bg-conic/longer from-[#ff0000] to-[#ff0000]/50";
    let (layout, pdf) = open(&document(r#""A4""#, &[class]));
    layout.render_page(0, scale, None).unwrap();
    pdf.render_page(0, scale, None).unwrap();
}
