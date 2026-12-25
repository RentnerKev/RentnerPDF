//! Opacity of whole boxes in both viewers: the engine's own pages and the
//! same pages read from the PDF.

use rentnerpdf::viewer::{Document, LayoutDocument};
use rentnerpdf::{Engine, EngineOptions, RenderInput};

use crate::pixel;

fn font() -> Vec<u8> {
    include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf").to_vec()
}

fn open(json: &str) -> (LayoutDocument, Document) {
    let layout = LayoutDocument::open(json.as_bytes().to_vec(), vec![font()], vec![]).unwrap();
    let engine = Engine::new(EngineOptions {
        default_fonts: vec![font()],
        ..EngineOptions::default()
    })
    .unwrap();
    let pdf = engine.render(RenderInput::new(json.as_bytes())).unwrap();
    (layout, Document::open(pdf).unwrap())
}

/// The largest difference of a color channel between both viewers.
fn difference(json: &str) -> u8 {
    let (layout, pdf) = open(json);
    let a = layout.render_page(0, 2.0, None).unwrap();
    let b = pdf.render_page(0, 2.0, None).unwrap();
    assert_eq!((a.width(), a.height()), (b.width(), b.height()));
    (0..a.height())
        .flat_map(|y| (0..a.width()).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let (a, b) = (pixel(&a, x, y), pixel(&b, x, y));
            a.into_iter().zip(b).map(|(a, b)| a.abs_diff(b))
        })
        .max()
        .unwrap()
}

#[test]
fn a_faded_box_blends_with_the_page_once() {
    let (layout, pdf) = open(
        r#"{"v":1,"pages":[{"size":{"width":60,"height":60},"children":[
            {"t":"view","className":"h-[40pt] w-[40pt] bg-[#ff0000] opacity-50","children":[
                {"t":"view","className":"h-[20pt] w-[20pt] bg-[#0000ff]"},
                {"t":"view","className":"h-[20pt] w-[20pt] bg-black opacity-50"}
            ]}
        ]}]}"#,
    );
    for scale in [1.0, 2.0] {
        let at = |x: f64, y: f64| {
            let place = ((x * scale) as u32, (y * scale) as u32);
            let frames = [
                layout.render_page(0, scale, None).unwrap(),
                pdf.render_page(0, scale, None).unwrap(),
            ];
            frames.map(|frame| pixel(&frame, place.0, place.1))
        };
        let near = |colors: [[u8; 4]; 2], expected: [u8; 4]| {
            for color in colors {
                let far = color.iter().zip(expected).any(|(a, b)| a.abs_diff(b) > 1);
                assert!(!far, "{color:?} instead of {expected:?}");
            }
        };
        // The red box does not show through the blue one.
        near(at(10.0, 10.0), [127, 127, 255, 255]);
        near(at(30.0, 10.0), [255, 127, 127, 255]);
        // Half black on red, then half of that on white.
        near(at(10.0, 30.0), [191, 127, 127, 255]);
        near(at(50.0, 50.0), [255; 4]);
    }
}

#[test]
fn both_viewers_draw_faded_text_outlines_and_clips_alike() {
    let faded = r#"{"v":1,"pages":[{"size":{"width":120,"height":90},"className":"p-[8pt] text-[9pt]","children":[
            {"t":"text","className":"bg-[#ffff00] opacity-40 font-bold italic","text":"Faded words"},
            {"t":"view","className":"mt-[6pt] h-[24pt] w-[60pt] overflow-hidden rounded-[8pt] bg-[#00ff00] opacity-60 outline-2 outline-offset-2 outline-black","children":[
                {"t":"text","className":"text-[20pt]","text":"Clipped words"}
            ]},
            {"t":"text","text":[
                {"t":"span","text":"Dark and "},
                {"t":"span","className":"bg-[#ff0000] opacity-30 underline","text":"faded"}
            ]}
        ]}]}"#;
    let opaque = ["opacity-40", "opacity-60", "opacity-30"]
        .iter()
        .fold(faded.to_owned(), |json, class| json.replace(class, ""));
    // The PDF rounds the positions of glyphs, so their edges differ a bit.
    let (faded, opaque) = (difference(faded), difference(&opaque));
    assert!(faded <= opaque, "{faded} instead of {opaque}");
}

#[test]
fn many_faded_boxes_fit_into_the_drawing_budget() {
    let boxes = r#"{"t":"view","className":"m-[1pt] h-[8pt] bg-[#ff0000] opacity-50"},"#;
    let json = format!(
        r#"{{"v":1,"pages":[{{"size":"A4","children":[{}{{"t":"text","text":"End"}}]}}]}}"#,
        boxes.repeat(70)
    );
    let (layout, pdf) = open(&json);
    let frame = layout.render_page(0, 4.0, None).unwrap();
    assert_eq!(pixel(&frame, 100, 20), [255, 127, 127, 255]);
    pdf.render_page(0, 4.0, None).unwrap();
}

#[test]
fn invisible_text_stays_in_the_page_content() {
    let (layout, pdf) = open(
        r#"{"v":1,"pages":[{"size":{"width":120,"height":40},"children":[
            {"t":"text","className":"opacity-0","text":"Invisible"}
        ]}]}"#,
    );
    let frame = layout.render_page(0, 1.0, None).unwrap();
    assert!((0..40).all(|y| (0..120).all(|x| pixel(&frame, x, y) == [255; 4])));
    for content in [layout.page_content(0), pdf.page_content(0)] {
        let text: String = content
            .unwrap()
            .text
            .into_iter()
            .map(|run| run.text)
            .collect();
        assert_eq!(text, "Invisible");
    }
}
