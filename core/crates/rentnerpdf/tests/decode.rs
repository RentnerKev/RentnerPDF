mod common;

use common::{engine, fixture, noto_sans};
use rentnerpdf::{Engine, EngineOptions, Error, ErrorCode, Limits};

fn render_error(input: &str) -> Error {
    engine()
        .render(input.as_bytes())
        .expect_err("invalid input")
}

fn limited(limits: Limits) -> Engine {
    Engine::new(EngineOptions {
        fonts: vec![noto_sans("NotoSans-Regular.ttf")],
        limits,
        ..EngineOptions::default()
    })
    .expect("engine")
}

#[test]
fn malformed_json_is_an_invalid_document() {
    let error = render_error("{\"v\":1,");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert!(error.message().contains("line 1"), "{error}");
}

#[test]
fn unknown_fields_and_node_kinds_are_rejected() {
    let unknown_field = render_error(r#"{"v":1,"pages":[],"colour":"red"}"#);
    assert_eq!(unknown_field.code(), ErrorCode::InvalidDocument);
    assert!(
        unknown_field.message().contains("colour"),
        "{unknown_field}"
    );

    let unknown_node = render_error(r#"{"v":1,"pages":[{"children":[{"t":"chart"}]}]}"#);
    assert_eq!(unknown_node.code(), ErrorCode::InvalidDocument);
    assert!(unknown_node.message().contains("chart"), "{unknown_node}");
}

/// A document with one table whose JSON fields are `table`.
fn table_error(table: &str) -> Error {
    render_error(&format!(
        r#"{{"v":1,"pages":[{{"children":[{{"t":"text","text":"x"}},{{"t":"table",{table}}}]}}]}}"#
    ))
}

#[test]
fn invalid_tables_are_rejected_with_their_path() {
    let cases = [
        (
            r#""children":[{"t":"row","header":true,"footer":true}]"#,
            ErrorCode::InvalidDocument,
            "pages[0].children[1].children[0]",
        ),
        (
            r#""children":[{"t":"row","children":[{"t":"cell"},{"t":"cell","colSpan":0}]}]"#,
            ErrorCode::InvalidDocument,
            "pages[0].children[1].children[0].children[1].colSpan",
        ),
        (
            r#""children":[{"t":"row","children":[{"t":"cell","rowSpan":65535}]}]"#,
            ErrorCode::InvalidDocument,
            "pages[0].children[1].children[0].children[0].rowSpan",
        ),
        (
            r#""children":[{"t":"row","children":[{"t":"cell","value":9007199254740992}]}]"#,
            ErrorCode::InvalidDocument,
            "pages[0].children[1].children[0].children[0].value",
        ),
        (
            r#""columns":[{"sum":false}],"runningTotals":{"carryForwardLabel":"a","broughtForwardLabel":"b"}"#,
            ErrorCode::InvalidDocument,
            "pages[0].children[1].runningTotals",
        ),
        (
            r#""columns":[{},{"format":{"minorUnits":19}}]"#,
            ErrorCode::InvalidDocument,
            "pages[0].children[1].columns[1].format.minorUnits",
        ),
        (
            r#""children":[{"t":"row","children":[{"t":"cell","colSpan":1000},{"t":"cell"}]}]"#,
            ErrorCode::LimitExceeded,
            "pages[0].children[1].children[0]",
        ),
        (
            r#""children":[{"t":"row","children":[{"t":"cell","rowSpan":2,"colSpan":600}]},{"t":"row","children":[{"t":"cell","colSpan":600}]}]"#,
            ErrorCode::LimitExceeded,
            "pages[0].children[1]",
        ),
    ];
    for (table, code, path) in cases {
        let error = table_error(table);
        assert_eq!(error.code(), code, "{table}: {error}");
        assert_eq!(error.path(), Some(path), "{table}: {error}");
    }
}

#[test]
fn table_class_strings_count_against_the_class_limits() {
    let error = limited(Limits {
        max_classes: 2,
        ..Limits::default()
    })
    .render(br#"{"v":1,"pages":[{"children":[{"t":"table","cellClassName":"a b c"}]}]}"#)
    .expect_err("too many classes");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert_eq!(error.path(), Some("pages[0].children[0].cellClassName"));
}

#[test]
fn rows_and_cells_belong_to_tables() {
    let row_outside = render_error(r#"{"v":1,"pages":[{"children":[{"t":"row"}]}]}"#);
    assert_eq!(row_outside.code(), ErrorCode::InvalidDocument);
    let text_in_table = table_error(r#""children":[{"t":"text","text":"x"}]"#);
    assert_eq!(text_in_table.code(), ErrorCode::InvalidDocument);
    let view_in_row = table_error(r#""children":[{"t":"row","children":[{"t":"view"}]}]"#);
    assert_eq!(view_in_row.code(), ErrorCode::InvalidDocument);
    let float_value =
        table_error(r#""children":[{"t":"row","children":[{"t":"cell","value":1.5}]}]"#);
    assert_eq!(float_value.code(), ErrorCode::InvalidDocument);
}

#[test]
fn table_rows_and_cells_count_against_the_node_limit() {
    let error = limited(Limits {
        max_nodes: 3,
        ..Limits::default()
    })
    .render(br#"{"v":1,"pages":[{"children":[{"t":"table","children":[{"t":"row","children":[{"t":"cell"},{"t":"cell"}]}]}]}]}"#)
    .expect_err("too many nodes");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert_eq!(
        error.path(),
        Some("pages[0].children[0].children[0].children[1]")
    );
}

#[test]
fn legacy_ir_version_is_rejected_with_its_path() {
    let error = render_error(r#"{"v":0,"pages":[]}"#);
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.path(), Some("v"));
    assert_eq!(
        error.to_string(),
        "INVALID_DOCUMENT: IR version 0 is not supported, this engine reads version 1 (at v)"
    );
}

#[test]
fn v1_rejects_null_on_optional_fields_and_accepts_it_for_page_overrides() {
    for input in [
        r#"{"v":1,"tagged":null,"pages":[{}]}"#,
        r#"{"v":1,"pages":[{"header":null}]}"#,
        r#"{"v":1,"pages":[{"style":{"width":null}}]}"#,
    ] {
        let error = render_error(input);
        assert_eq!(error.code(), ErrorCode::InvalidDocument);
        assert!(error.message().contains("null"), "{error}");
    }

    engine()
        .render(br#"{"v":1,"pages":[{"first":{"header":null,"footer":null,"letterhead":null}}]}"#)
        .expect("page variants can remove inherited regions");
}

#[test]
fn the_ir_version_is_checked_before_unknown_fields() {
    // A newer document with fields this engine does not know names the
    // version, not the first unknown field.
    let newer =
        render_error(r#"{"v":7,"pages":[{"children":[{"t":"chart"}]}],"futureField":true}"#);
    assert_eq!(newer.path(), Some("v"));
    assert_eq!(
        newer.message(),
        "IR version 7 is not supported, this engine reads version 1"
    );
    // The current version keeps the precise field error.
    let current = render_error(r#"{"v":1,"pages":[],"futureField":true}"#);
    assert_eq!(current.path(), None);
    assert!(current.message().contains("futureField"), "{current}");
    // A version that is no number is a plain decoding error.
    let text = render_error(r#"{"v":"1","pages":[]}"#);
    assert!(text.message().contains("invalid type"), "{text}");
}

#[test]
fn custom_page_sizes_must_be_valid_pdf_boxes() {
    let error = render_error(r#"{"v":1,"pages":[{},{"size":{"width":2,"height":100}}]}"#);
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.path(), Some("pages[1].size"));
}

#[test]
fn node_count_and_depth_limits_report_the_first_offending_node() {
    let nodes = limited(Limits {
        max_nodes: 2,
        ..Limits::default()
    })
    .render(br#"{"v":1,"pages":[{"children":[{"t":"view"},{"t":"view"},{"t":"view"}]}]}"#)
    .expect_err("too many nodes");
    assert_eq!(nodes.code(), ErrorCode::LimitExceeded);
    assert_eq!(nodes.path(), Some("pages[0].children[2]"));

    let depth = limited(Limits {
        max_depth: 2,
        ..Limits::default()
    })
    .render(br#"{"v":1,"pages":[{"children":[{"t":"view","children":[{"t":"view","children":[{"t":"view"}]}]}]}]}"#)
    .expect_err("too deep");
    assert_eq!(depth.code(), ErrorCode::LimitExceeded);
    assert_eq!(
        depth.path(),
        Some("pages[0].children[0].children[0].children[0]")
    );
}

#[test]
fn input_size_and_page_limits_apply_before_and_after_layout() {
    let input = limited(Limits {
        max_input_bytes: 10,
        ..Limits::default()
    })
    .render(&fixture("ir/hello.json"))
    .expect_err("input too large");
    assert_eq!(input.code(), ErrorCode::LimitExceeded);

    let declared = limited(Limits {
        max_pages: 1,
        ..Limits::default()
    })
    .render(br#"{"v":1,"pages":[{},{}]}"#)
    .expect_err("too many declared pages");
    assert_eq!(declared.code(), ErrorCode::LimitExceeded);

    let lines = vec!["Line"; 100].join("\\n");
    let overflow = limited(Limits {
        max_pages: 2,
        ..Limits::default()
    })
    .render(
        format!(r#"{{"v":1,"pages":[{{"children":[{{"t":"text","text":"{lines}"}}]}}]}}"#)
            .as_bytes(),
    )
    .expect_err("overflow pages exceed the limit");
    assert_eq!(overflow.code(), ErrorCode::LimitExceeded);
}
