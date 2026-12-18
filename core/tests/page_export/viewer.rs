//! Exported pages in the package's own viewer: their order and size, the
//! selectable text, the links and the form fields.
use rentnerpdf::viewer::{Document, LinkDestination, PageContent};
use rentnerpdf::{PageSelection, PdfMerge};

use crate::source::{Source, form};
use crate::{engine, export, export_pages, fixture};

#[track_caller]
fn view(pdf: Vec<u8>) -> Document {
    Document::open(pdf).expect("the viewer opens the PDF")
}

#[track_caller]
fn content(document: &Document, page: usize) -> PageContent {
    document.page_content(page).expect("page content")
}

fn text(content: &PageContent) -> String {
    let runs = content.text.iter().map(|region| region.text.as_str());
    runs.collect::<String>().trim().to_owned()
}

/// Name and value of every field on a page.
fn fields(document: &Document, page: usize) -> Vec<(String, String)> {
    let fields = content(document, page).fields.into_iter();
    fields.map(|field| (field.name, field.value)).collect()
}

#[test]
fn the_viewer_shows_order_size_and_rotation() {
    // Mixed sizes, a page that is turned already and a cropped one.
    let source = Source::new(&[
        "/MediaBox[0 0 200 100]",
        "/MediaBox[0 0 300 150]/Rotate 90",
        "/MediaBox[0 0 400 200]/CropBox[50 30 250 130]",
    ])
    .build();
    let pages = [
        PageSelection::page(2).rotated(90),
        PageSelection::range(0, 1).rotated(270),
    ];
    let document = view(export(&source, &pages));
    let shown: Vec<_> = (0..document.page_count())
        .map(|page| {
            let size = document.page_size(page).expect("page size");
            (text(&content(&document, page)), size)
        })
        .collect();
    assert_eq!(
        shown,
        [
            ("Page 2".to_owned(), (100.0, 200.0)),
            ("Page 0".to_owned(), (100.0, 200.0)),
            ("Page 1".to_owned(), (300.0, 150.0)),
        ]
    );
}

#[test]
fn links_and_bookmarks_work_in_the_viewer() {
    let source = Source::plain(3)
        .catalog("/Names<</Dests<</Names[(end)[8 0 R/XYZ 5 60 null]]>>>>")
        .catalog("/Outlines 10 0 R")
        .page(
            0,
            "/Annots[<</Subtype/Link/Rect[10 10 50 30]/A<</S/GoTo/D(end)>>>>\
             <</Subtype/Link/Rect[10 40 50 60]/Dest[6 0 R/Fit]>>\
             <</Subtype/Link/Rect[10 70 50 90]\
             /A<</S/URI/URI(https://example.test/)>>>>]",
        )
        .object("<</Type/Outlines/First 11 0 R/Last 11 0 R/Count 1>>")
        .object("<</Title(End)/Parent 10 0 R/Dest(end)>>")
        .build();
    let document = view(export_pages(&source, &[2, 0]));
    let links = content(&document, 1).links;
    assert!(
        matches!(
            links.iter().map(|link| &link.destination).collect::<Vec<_>>()[..],
            [
                LinkDestination::Page { index: 0, .. },
                LinkDestination::Uri(uri),
            ] if uri.starts_with("https://example.test")
        ),
        "{links:?}"
    );
    let outline = document.outline_json().expect("bookmarks");
    let outline: serde_json::Value = serde_json::from_slice(&outline).expect("JSON");
    assert_eq!(outline[0]["title"], "End");
    assert_eq!(outline[0]["page"], 0);
}

#[test]
fn form_fields_keep_their_names_and_values_in_the_viewer() {
    // The source also has an XFA form, for which the viewer shows no fields.
    let source = form();
    assert_eq!(fields(&view(source.clone()), 0), []);
    let document = view(export_pages(&source, &[2, 0]));
    for page in 0..2 {
        let shown = fields(&document, page);
        let shown: Vec<_> = shown
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        assert_eq!(shown, [("group.name", "Sample value"), ("choice", "b")]);
    }

    let source = fixture("pdf/viewer-form.pdf");
    let shown = fields(&view(export_pages(&source, &[0])), 0);
    assert!(!shown.is_empty());
    assert_eq!(shown, fields(&view(source), 0));
}

#[test]
fn merged_forms_show_the_values_of_their_documents() {
    let values = |document: &Document| {
        let pages = 0..document.page_count();
        pages.map(|page| fields(document, page)).collect::<Vec<_>>()
    };
    let source = fixture("pdf/viewer-form.pdf");
    let merge = PdfMerge::new()
        .document(source.clone())
        .document(Source::plain(1).build())
        .document(source.clone());
    let merged = view(engine().merge_pdfs(merge).expect("merged PDF"));
    let original = values(&view(source));
    let renamed: Vec<_> = original[0]
        .iter()
        .map(|(name, value)| {
            let (top, rest) = name.split_at(name.find('.').unwrap_or(name.len()));
            (format!("{top}_2{rest}"), value.clone())
        })
        .collect();
    assert!(!renamed.is_empty());
    assert_eq!(values(&merged), [original[0].clone(), Vec::new(), renamed]);
}
