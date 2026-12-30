//! Notes in the PDF: text annotations with an icon of their own, also with
//! standards. Their elements for tagged PDFs are tested in `tagging.rs`.
mod common;

use common::engine;
use rentnerpdf::{Engine, ErrorCode};

const NOTES: &str = r##"{"className":"p-[20pt]","notes":[{"text":"Page"}],"children":[
    {"t":"text","role":"h1","text":["Title",{"t":"note","text":"One\nTwo ä","title":"Kim (Sales)","color":"#336699","date":"2026-12-30T08:15:00+01:00"}," goes on"]},
    {"t":"view","className":"h-[50pt] w-[90pt]","notes":[{"text":"Box","date":"2026-12-30"}],"children":[{"t":"text","text":"Text"}]}]}"##;

fn document(fields: &str) -> String {
    format!(
        r#"{{"v":1,"meta":{{"title":"Notes","lang":"en","creationDate":"2026-12-30T08:00:00Z"}}{fields},"pages":[{NOTES}]}}"#
    )
}

fn render(json: &str) -> Vec<u8> {
    engine().render(json).expect("render")
}

/// The dictionaries of the notes, one per annotation.
fn annotations(pdf: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(pdf);
    text.split("endobj")
        .filter(|object| object.contains("/Subtype/Text/"))
        .map(|object| {
            object
                .split_once("obj")
                .expect("an object")
                .1
                .trim()
                .to_owned()
        })
        .collect()
}

#[test]
fn notes_are_text_annotations_with_an_icon() {
    let pdf = render(&document(""));
    let found = annotations(&pdf);
    assert_eq!(found.len(), 3);
    let page = &found[0];
    assert!(
        page.contains("/Contents(Page)") && page.contains("/C[1 0.87 0.3]"),
        "{page}"
    );
    assert!(!page.contains("/T(") && !page.contains("/M("), "{page}");
    let title = &found[1];
    for part in [
        "/Type/Annot",
        "/Name/Comment",
        "/T(Kim \\(Sales\\))",
        "/C[0.2 0.4 0.6]",
        // Printed, and with the size and direction of the icon kept.
        "/F 28",
        "/AP<</N ",
        // Lines end with a carriage return in UTF-16.
        "004F006E0065000D00540077006F002000E4",
        "/M(D:20261230081500+01'00)",
    ] {
        assert!(title.contains(part), "{part} is not in {title}");
    }
    assert!(found[2].contains("/M(D:20261230"), "{}", found[2]);
    // The default color has one icon for both of its notes.
    let icon = |note: &str| {
        note.split_once("/N ")
            .unwrap()
            .1
            .split_once(' ')
            .unwrap()
            .0
            .to_owned()
    };
    assert_eq!(icon(&found[0]), icon(&found[2]));
    assert_ne!(icon(&found[0]), icon(&found[1]));
    assert_eq!(pdf, render(&document("")));
}

#[test]
fn standards_accept_notes() {
    for standard in ["pdf-a-1b", "pdf-a-2b", "pdf-a-3b", "pdf-a-4", "pdf-ua-1"] {
        let pdf = render(&document(&format!(r#","standards":["{standard}"]"#)));
        assert_eq!(annotations(&pdf).len(), 3, "{standard}");
    }
}

#[test]
fn lines_of_a_note_end_the_same_way() {
    let note = |text: &str| {
        let pdf = render(&format!(
            r#"{{"v":1,"pages":[{{"notes":[{{"text":"{text}"}}]}}]}}"#
        ));
        annotations(&pdf)
    };
    let expected = note(r"One\nTwo\n\nThree");
    assert_eq!(expected.len(), 1);
    assert_eq!(note(r"One\r\nTwo\r\n\r\nThree"), expected);
    assert_eq!(note(r"One\rTwo\r\rThree"), expected);
}

#[test]
fn a_note_has_limits() {
    let refused = |engine: &Engine, note: String| {
        let error = engine
            .render(format!(r#"{{"v":1,"pages":[{{"notes":[{note}]}}]}}"#).as_str())
            .expect_err("a large note");
        assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
        error.path().expect("a path").to_owned()
    };
    let engine = engine();
    let long = "a".repeat(1024 * 1024 + 1);
    let note = format!(r#"{{"text":"{long}"}}"#);
    assert_eq!(refused(&engine, note), "pages[0].notes[0].text");
    // The color is not even parsed.
    let color = format!("rgb({})", "0 ".repeat(100_000));
    let note = format!(r#"{{"text":"a","color":"{color}"}}"#);
    assert_eq!(refused(&engine, note), "pages[0].notes[0].color");
}

#[track_caller]
fn assert_refused(engine: &Engine, page: &str, path: &str, message: &str) {
    let json = format!(r#"{{"v":1,"pages":[{page}]}}"#);
    let error = engine.render(json.as_str()).expect_err("a wrong note");
    assert_eq!(error.code(), ErrorCode::InvalidDocument, "{error}");
    assert_eq!(error.path(), Some(path), "{error}");
    assert!(error.message().contains(message), "{error}");
}

#[test]
fn wrong_notes_are_explained_where_they_are() {
    let engine = engine();
    let page = |note: &str| format!(r#"{{"notes":[{{"text":"a"}},{note}]}}"#);
    for (note, field) in [
        (r#"{"text":""}"#, "text"),
        (r##"{"text":"a","color":"#ff000080"}"##, "color"),
        (r#"{"text":"a","date":"soon"}"#, "date"),
    ] {
        let path = format!("pages[0].notes[1].{field}");
        assert_refused(&engine, &page(note), &path, field);
    }
    assert_refused(
        &engine,
        r#"{"children":[{"t":"text","text":["a",{"t":"span","text":[{"t":"note","text":" "}]}]}]}"#,
        "pages[0].children[0].text[1].text[0].text",
        "text",
    );
    assert_refused(
        &engine,
        r#"{"children":[{"t":"view","notes":[{"text":"a"}],"field":{"type":"text","name":"a","label":"A"}}]}"#,
        "pages[0].children[0].notes",
        "a form field cannot have a note",
    );
}
