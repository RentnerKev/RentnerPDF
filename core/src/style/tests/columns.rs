//! `columns-*` classes, as Tailwind CSS reads them, and where they apply.

use super::{issue, style, system};
use crate::decode::decode;
use crate::limits::Limits;
use crate::style::units::Length;
use crate::style::{DocumentStyles, style_document};
use crate::warning::{Warning, WarningCode};

/// The number and the width of the columns of a box with these classes.
fn columns(classes: &str) -> Option<(Option<u16>, Option<Length>)> {
    let columns = style(&system(), classes).block_columns()?;
    Some((columns.count, columns.width))
}

#[test]
fn numbers_and_widths() {
    let rem = |rem: f32| Length::pt(rem * 12.0);
    for (class, count, width) in [
        ("columns-1", Some(1), None),
        ("columns-3", Some(3), None),
        ("columns-3xs", None, Some(rem(16.0))),
        ("columns-xs", None, Some(rem(20.0))),
        ("columns-7xl", None, Some(rem(80.0))),
        ("columns-[0]", None, Some(Length::pt(0.0))),
        ("columns-[4]", Some(4), None),
        ("columns-[45pt]", None, Some(Length::pt(45.0))),
        ("columns-[2_45pt]", Some(2), Some(Length::pt(45.0))),
        ("columns-[45pt_2]", Some(2), Some(Length::pt(45.0))),
        ("columns-[auto_45pt]", None, Some(Length::pt(45.0))),
        ("columns-2 columns-xs", None, Some(rem(20.0))),
    ] {
        assert_eq!(columns(class), Some((count, width)), "{class}");
    }
    for classes in ["columns-auto", "columns-3 columns-auto", "columns-[auto]"] {
        assert_eq!(columns(classes), None, "{classes}");
    }
}

#[test]
fn flex_and_grid_containers_have_no_columns() {
    for classes in ["flex columns-2", "columns-2 grid", "inline-flex columns-xs"] {
        assert_eq!(columns(classes), None, "{classes}");
    }
    assert!(columns("block columns-2").is_some());
}

#[test]
fn values_tailwind_rejects_are_reported() {
    let system = system();
    for class in [
        "columns",
        "columns-0",
        "columns-01",
        "columns-1.5",
        "columns-1001",
        "columns-full",
        "-columns-2",
        "columns-[]",
        "columns-[50%]",
        "columns-[-45pt]",
        "columns-[2_3]",
        "columns-[45pt_60pt]",
        "columns-[2_45pt_auto]",
    ] {
        let code = issue(&system, class).code;
        assert!(
            matches!(code, WarningCode::InvalidValue | WarningCode::UnknownClass),
            "{class}: {code:?}"
        );
    }
}

fn styled(json: &str, strict: bool) -> Result<(DocumentStyles, Vec<Warning>), crate::Error> {
    let document = decode(json.as_bytes(), &Vec::<Vec<u8>>::new(), &Limits::default())?;
    style_document(&document, &system(), strict)
}

/// Where a page with `classes` and `content` has warnings, which are all about
/// columns.
fn nested(classes: &str, content: &str) -> Vec<String> {
    let json = format!(
        r#"{{"v":1,"pages":[{{"className":"{classes}","header":{{"t":"text","text":"a","className":"columns-2"}},"children":[{content}]}}]}}"#
    );
    let (_, warnings) = styled(&json, false).expect("styles");
    let strict = styled(&json, true).err().map(|error| error.to_string());
    assert_eq!(
        strict.is_some_and(|error| error.contains("columns inside of columns")),
        !warnings.is_empty()
    );
    let path = |warning: &Warning| {
        assert_eq!(warning.code(), WarningCode::UnsupportedClass);
        warning.path().unwrap_or_default().to_owned()
    };
    warnings.iter().map(path).collect()
}

#[test]
fn columns_inside_of_columns_are_reported() {
    for (content, path) in [
        (
            r#"{"t":"view","className":"columns-3","children":[]}"#,
            "pages[0].children[0]",
        ),
        (
            r#"{"t":"view","className":"flex","children":[{"t":"text","text":"b","className":"columns-xs"}]}"#,
            "pages[0].children[0].children[0]",
        ),
        (
            r#"{"t":"table","children":[{"t":"row","children":[{"t":"cell","className":"columns-2","children":[]}]}]}"#,
            "pages[0].children[0].children[0].children[0]",
        ),
    ] {
        // The header is not in the columns of the page.
        assert_eq!(nested("columns-2", content), [path]);
        for outside in ["", "grid columns-2", "columns-auto"] {
            assert!(nested(outside, content).is_empty(), "{outside}: {path}");
        }
    }
    // Tables and rows have no columns, only cells.
    let table = r#"{"t":"table","className":"columns-2","children":[{"t":"row","className":"columns-2","children":[{"t":"cell","className":"columns-2","children":[]}]}]}"#;
    assert!(nested("", table).is_empty());
    // A class is reported once for a document, like every other one.
    let view = r#"{"t":"view","className":"columns-3","children":[]}"#;
    assert_eq!(nested("columns-2", &format!("{view},{view}")).len(), 1);
}
