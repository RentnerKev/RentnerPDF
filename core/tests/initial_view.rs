//! How a PDF reader opens the document (`initialView`), and the date of the
//! last change.

mod common;

use common::{assert_error, contains, render, render_error};
use rentnerpdf::ErrorCode;

fn document(properties: &str) -> String {
    format!(
        r#"{{"v":1,{properties},"pages":[{{"children":[{{"t":"text","text":"One"}}]}},{{"size":{{"width":300,"height":200}},"children":[{{"t":"text","text":"Two"}}]}}]}}"#
    )
}

fn view(view: &str) -> Vec<u8> {
    render(&document(&format!(r#""initialView":{view}"#)), vec![]).expect("render")
}

#[test]
fn nothing_is_written_without_a_view() {
    let plain = render(&document(r#""meta":{}"#), vec![]).expect("render");
    for entry in ["/OpenAction", "/PageLayout", "/PageMode"] {
        assert!(!contains(&plain, entry), "{entry}");
    }
    assert!(plain == view("{}"), "an empty view changes the file");
}

#[test]
fn a_page_and_a_zoom_become_the_open_action() {
    for (properties, destination) in [
        (r#"{"page":2}"#, "/XYZ null null 0]"),
        (r#"{"page":2,"zoom":1.5}"#, "/XYZ null null 1.5]"),
        (r#"{"page":2,"zoom":"page"}"#, "/Fit]"),
        (r#"{"page":2,"zoom":"page-width"}"#, "/FitH null]"),
    ] {
        let pdf = view(properties);
        assert!(contains(&pdf, "/OpenAction["), "{properties}");
        assert!(contains(&pdf, destination), "{properties}");
    }
}

#[test]
fn layouts_scroll_unless_one_page_at_a_time_is_asked_for() {
    for (properties, name) in [
        (r#"{"layout":"single"}"#, "/PageLayout/OneColumn"),
        (r#"{"layout":"spread"}"#, "/PageLayout/TwoColumnLeft"),
        (
            r#"{"layout":"spread-after-cover"}"#,
            "/PageLayout/TwoColumnRight",
        ),
        (r#"{"scroll":false}"#, "/PageLayout/SinglePage"),
        (r#"{"scroll":true}"#, "/PageLayout/OneColumn"),
        (
            r#"{"layout":"spread","scroll":false}"#,
            "/PageLayout/TwoPageLeft",
        ),
        (
            r#"{"layout":"spread-after-cover","scroll":false}"#,
            "/PageLayout/TwoPageRight",
        ),
    ] {
        assert!(contains(&view(properties), name), "{properties}");
    }
}

#[test]
fn the_sidebar_becomes_the_page_mode() {
    for (sidebar, name) in [
        ("outline", "/PageMode/UseOutlines"),
        ("thumbnails", "/PageMode/UseThumbs"),
        ("attachments", "/PageMode/UseAttachments"),
        ("none", "/PageMode/UseNone"),
    ] {
        let pdf = view(&format!(r#"{{"sidebar":"{sidebar}"}}"#));
        assert!(contains(&pdf, name), "{sidebar}");
        assert!(!contains(&pdf, "/OpenAction"), "{sidebar}");
    }
}

#[test]
fn printing_comes_before_the_page() {
    let print = view(r#"{"print":true}"#);
    assert!(contains(&print, "/OpenAction<</S/Named/N/Print>>"));
    let both = view(r#"{"print":true,"page":2,"zoom":"page"}"#);
    assert!(contains(
        &both,
        "/OpenAction<</S/Named/N/Print/Next<</S/GoTo/D["
    ));
    assert!(!contains(&view(r#"{"print":false}"#), "/OpenAction"));
}

#[test]
fn a_page_outside_the_document_fails() {
    for page in [0, 3] {
        let error = render_error(&document(&format!(r#""initialView":{{"page":{page}}}"#)));
        assert_error(&error, ErrorCode::InvalidDocument, "initialView.page");
        assert!(error.to_string().contains("2 pages"), "{error}");
    }
}

#[test]
fn unusable_values_fail_with_their_path() {
    for (properties, path) in [
        (r#"{"zoom":0.05}"#, "initialView.zoom"),
        (r#"{"zoom":65}"#, "initialView.zoom"),
        (r#"{"zoom":"width"}"#, "initialView.zoom"),
        (r#"{"layout":"book"}"#, "initialView.layout"),
        (r#"{"page":1.5}"#, "initialView.page"),
    ] {
        let error = render_error(&document(&format!(r#""initialView":{properties}"#)));
        assert_error(&error, ErrorCode::InvalidDocument, path);
    }
}

#[test]
fn archives_refuse_the_print_dialog_and_keep_the_rest() {
    let archive = |view: &str| {
        document(&format!(
            r#""standards":["pdf-a-3b"],"meta":{{"title":"Letter","creationDate":"2026-12-01"}},"initialView":{view}"#
        ))
    };
    let error = render_error(&archive(r#"{"print":true}"#));
    assert_error(&error, ErrorCode::StandardViolation, "initialView.print");
    let pdf = render(
        &archive(r#"{"page":2,"zoom":"page","layout":"spread"}"#),
        vec![],
    )
    .expect("render");
    assert!(contains(&pdf, "/PageLayout/TwoColumnLeft"));
    assert!(contains(&pdf, "/OpenAction["));
}

#[test]
fn old_versions_of_the_format_leave_out_what_they_do_not_know() {
    let pdf = render(
        &document(
            r#""standards":["pdf-a-1b"],"meta":{"title":"Letter","creationDate":"2026-12-01"},"initialView":{"layout":"spread","scroll":false,"sidebar":"attachments"}"#,
        ),
        vec![],
    )
    .expect("render");
    assert!(contains(&pdf, "/PageLayout/TwoColumnLeft"));
    assert!(!contains(&pdf, "/PageMode"));
}

#[test]
fn the_date_of_the_last_change_defaults_to_the_creation() {
    let dates =
        |meta: &str| render(&document(&format!(r#""meta":{{{meta}}}"#)), vec![]).expect("render");
    let created = dates(r#""creationDate":"2026-12-01T09:30:00Z""#);
    assert!(contains(&created, "/ModDate(D:20261201093000Z)"));
    let both = dates(
        r#""creationDate":"2026-12-01T09:30:00Z","modificationDate":"2026-12-05T10:00:00+01:00""#,
    );
    assert!(contains(&both, "/CreationDate(D:20261201093000Z)"));
    assert!(contains(&both, "/ModDate(D:20261205100000+01'00)"));
    assert!(contains(
        &both,
        "<xmp:ModifyDate>2026-12-05T10:00:00+01:00</xmp:ModifyDate>"
    ));
    let changed = dates(r#""modificationDate":"2026-12-05T10:00:00Z""#);
    assert!(contains(&changed, "/ModDate(D:20261205100000Z)"));
    assert!(!contains(&changed, "/CreationDate"));

    let error = render_error(&document(r#""meta":{"modificationDate":"05.12.2026"}"#));
    assert_error(&error, ErrorCode::InvalidDocument, "meta.modificationDate");
}
