//! Text and links in columns in both viewers: the engine's own pages and the
//! same pages read from the PDF.

use rentnerpdf::viewer::{Document, LayoutDocument, PageContent};
use rentnerpdf::{Engine, EngineOptions, RenderInput};

fn font() -> Vec<u8> {
    include_bytes!("../../../web/src/fonts/NotoSans-Regular.ttf").to_vec()
}

const FIRST: &str = "A short paragraph.";
const LINK: &str =
    "A link that goes on in the next column, because it has more lines than fit into the first one";

/// The only page, 220 points wide, of a tagged document with two columns of
/// 100 points in both viewers.
fn contents(dir: &str) -> [PageContent; 2] {
    let json = format!(
        r#"{{"v":1,"tagged":true,"meta":{{"title":"Columns","lang":"en"}},"pages":[{{"size":{{"width":220,"height":200}},"children":[
            {{"t":"view","dir":"{dir}","className":"columns-2 gap-[20pt] text-[10pt]","children":[
                {{"t":"text","text":"{FIRST}"}},
                {{"t":"text","text":[{{"t":"span","text":"{LINK}","href":"https://example.com"}},"."]}}
            ]}}
        ]}}]}}"#
    );
    let layout = LayoutDocument::open(json.as_bytes().to_vec(), vec![font()], vec![]).unwrap();
    let engine = Engine::new(EngineOptions {
        default_fonts: vec![font()],
        ..EngineOptions::default()
    })
    .unwrap();
    let pdf = engine.render(RenderInput::new(json.as_bytes())).unwrap();
    [
        layout.page_content(0).unwrap(),
        Document::open(pdf).unwrap().page_content(0).unwrap(),
    ]
}

/// The column of a part of the page, which may not reach into the other.
#[track_caller]
fn column(x: f64, width: f64) -> usize {
    assert!(x + width <= 100.5 || x >= 119.5, "{width} points at {x}");
    usize::from(x > 100.0)
}

#[test]
fn text_and_links_follow_the_columns() {
    for (dir, first) in [("ltr", 0), ("rtl", 1)] {
        for (name, content) in ["layout", "PDF"].iter().zip(contents(dir)) {
            let text: String = content.text.iter().map(|run| run.text.as_str()).collect();
            let without_spaces = |text: &str| text.replace(char::is_whitespace, "");
            assert_eq!(
                without_spaces(&text),
                without_spaces(&format!("{FIRST}{LINK}.")),
                "{name}, {dir}"
            );
            // Selecting text goes down one column, then down the other.
            let mut columns: Vec<usize> = content
                .text
                .iter()
                .filter(|run| !run.text.trim().is_empty())
                .map(|run| column(run.rect.x0, run.rect.width()))
                .collect();
            columns.dedup();
            assert_eq!(columns, [first, 1 - first], "{name}, {dir}");
            // The link has areas in both columns.
            let mut links: Vec<usize> = content
                .links
                .iter()
                .map(|link| column(link.rect.x0, link.rect.width()))
                .collect();
            links.dedup();
            assert_eq!(links, [first, 1 - first], "{name}, {dir}");
        }
    }
}
