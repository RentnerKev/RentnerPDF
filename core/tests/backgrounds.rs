//! Images behind boxes in the PDF file: stored once, repeated by a pattern,
//! and left out of the structure of tagged documents.
mod common;

use common::{contains, count, fixture, render, streams};

const DOTS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><circle cx="4" cy="4" r="2" fill="#0f766e"/></svg>"##;

/// Two pages with this image, on the page, in boxes, a row and a cell.
fn everywhere(class: &str) -> String {
    let page = format!(
        r#"{{"className":"{class}","background":0,"children":[
            {{"t":"view","className":"h-20 {class}","background":0}},
            {{"t":"view","className":"h-10 {class}","background":0}},
            {{"t":"table","children":[
                {{"t":"row","className":"{class}","background":0,"children":[
                    {{"t":"cell","className":"h-10 {class}","background":0}}
                ]}}
            ]}}
        ]}}"#
    );
    format!(
        r#"{{"v":1,"meta":{{"title":"Report","lang":"en"}},"tagged":true,"pages":[{page},{page}]}}"#
    )
}

#[test]
fn an_image_is_stored_once() {
    for class in ["bg-repeat", "bg-cover", "bg-size-[10pt]"] {
        let pdf = render(&everywhere(class), vec![fixture("images/photo.jpg")]).expect("render");
        assert_eq!(count(&pdf, "/Subtype/Image"), 1, "{class}");
    }
    // The drawing of an SVG, too, unless it is so small that an object of its
    // own costs more.
    let dots: String = (0..9)
        .map(|index| {
            let (x, y) = (index % 3 * 8 + 4, index / 3 * 8 + 4);
            format!(r##"<circle cx="{x}" cy="{y}" r="2" fill="#0f766e"/>"##)
        })
        .collect();
    let svg =
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24">{dots}</svg>"#);
    let pdf = render(&everywhere("bg-size-[10pt]"), vec![svg.into()]).expect("render");
    let drawings = streams(&pdf)
        .iter()
        .filter(|stream| stream.contains("0.05882353"))
        .count();
    assert_eq!(drawings, 1);
}

#[test]
fn tiny_images_stay_small_in_the_file() {
    let json =
        |class: &str| format!(r#"{{"v":1,"pages":[{{"className":"{class}","background":0}}]}}"#);
    let single = render(&json("bg-cover"), vec![DOTS.into()]).expect("render");
    // More than 80 million images on the page.
    let tiny = render(&json("bg-size-[0.075pt]"), vec![DOTS.into()]).expect("render");
    assert!(contains(&tiny, "/PatternType 1"));
    assert!(
        tiny.len() < single.len() + 1_000,
        "{} and {}",
        tiny.len(),
        single.len()
    );
}

#[test]
fn an_image_behind_a_box_is_decoration() {
    for asset in [fixture("images/photo.jpg"), DOTS.into()] {
        for class in ["bg-repeat", "bg-no-repeat"] {
            let pdf = render(&everywhere(class), vec![asset.clone()]).expect("render");
            assert!(!contains(&pdf, "/S/Figure"), "{class}");
            let pages: Vec<_> = streams(&pdf)
                .iter()
                .filter(|stream| stream.contains("/Artifact"))
                .map(|content| drawn_in_artifacts(content))
                .collect();
            assert_eq!(pages.len(), 2, "{class}");
            assert_eq!(pages.concat(), [true; 10], "{class}");
        }
    }
}

/// Whether each image and each filled shape of a content stream is part of an
/// artifact.
fn drawn_in_artifacts(content: &str) -> Vec<bool> {
    // The writer puts no space in front of names and dictionaries.
    let content = content
        .replace('/', " /")
        .replace("<<", " << ")
        .replace(">>", " >> ");
    let mut open = Vec::new();
    let mut name = "";
    let mut drawn = Vec::new();
    for token in content.split_whitespace() {
        match token {
            "BDC" | "BMC" => open.push(name == "/Artifact"),
            "EMC" => {
                open.pop().expect("marked content");
            }
            "Do" | "f" => drawn.push(open.contains(&true)),
            _ if token.starts_with("/Artifact") || token.starts_with("/P") => name = token,
            _ => {}
        }
    }
    drawn
}
