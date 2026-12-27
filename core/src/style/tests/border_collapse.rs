//! `border-collapse` and `border-separate`: which one applies, and the
//! warning on boxes that are no table.

use super::{style, system};
use crate::decode::decode;
use crate::limits::Limits;
use crate::style::style_document;
use crate::warning::{Warning, WarningCode};

#[test]
fn the_last_class_wins() {
    let system = system();
    for (classes, expected) in [
        ("border", None),
        ("border-collapse", Some(true)),
        ("border-separate", Some(false)),
        ("border-collapse border-separate", Some(false)),
        ("border-separate border border-collapse", Some(true)),
    ] {
        assert_eq!(
            style(&system, classes).border_collapse,
            expected,
            "{classes}"
        );
    }
}

/// Where a page with `content` has the warning, also as an error.
fn reported(content: &str) -> Vec<String> {
    let json = format!(r#"{{"v":1,"pages":[{{"children":[{content}]}}]}}"#);
    let document =
        decode(json.as_bytes(), &Vec::<Vec<u8>>::new(), &Limits::default()).expect("document");
    let (_, warnings) = style_document(&document, &system(), false).expect("styles");
    assert_eq!(
        style_document(&document, &system(), true).is_err(),
        !warnings.is_empty()
    );
    let path = |warning: &Warning| {
        assert_eq!(warning.code(), WarningCode::UnsupportedClass);
        assert!(warning.message().contains("on the `Table`"));
        warning.path().unwrap_or_default().to_owned()
    };
    warnings.iter().map(path).collect()
}

#[test]
fn only_tables_have_collapsed_borders() {
    let table = |table: &str, row: &str, cell: &str| {
        format!(
            r#"{{"t":"table","className":"{table}","children":[{{"t":"row","className":"{row}","children":[{{"t":"cell","className":"{cell}","children":[]}}]}}]}}"#
        )
    };
    let class = "border-collapse";
    let path = "pages[0].children[0]";
    for (content, expected) in [
        (table(class, "", ""), None),
        (table("border-separate", "", ""), None),
        (table("", class, ""), Some(format!("{path}.children[0]"))),
        (
            table(class, "", "border-separate"),
            Some(format!("{path}.children[0].children[0]")),
        ),
        (
            format!(r#"{{"t":"view","className":"{class}","children":[]}}"#),
            Some(path.to_owned()),
        ),
        (
            format!(r#"{{"t":"text","text":"a","className":"{class}"}}"#),
            Some(path.to_owned()),
        ),
    ] {
        assert_eq!(reported(&content), Vec::from_iter(expected), "{content}");
    }
}
