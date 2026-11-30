//! JSON IR decoding and style normalization (paths A and B).

mod common;

use common::{body, json, json_error};
use serde_json::json;

#[test]
fn normalizes_style_objects_like_react() {
    let ir = json(
        r#"{"v":1,"pages":[{"c":[{"t":"view","style":{"fontSize":12,"lineHeight":1.5,"flexGrow":1,"marginTop":0,"color":" red ","--x":3,"msTransform":"none","WebkitLineClamp":2,"padding":"1mm 2mm","hidden":null,"flag":true,"empty":"","blank":"  "}}]}]}"#,
        &[],
    );
    assert_eq!(
        body(&ir)[0]["style"],
        json!({
            "font-size": "12px",
            "line-height": "1.5",
            "flex-grow": "1",
            "margin-top": "0",
            "color": "red",
            "--x": "3",
            "-ms-transform": "none",
            "-webkit-line-clamp": "2",
            "padding": "1mm 2mm",
            "blank": ""
        })
    );
}

#[test]
fn merges_text_and_wraps_inline_runs() {
    let ir = json(
        r#"{"v":1,"pages":[{"c":["  ",{"t":"text","c":["a","b",{"t":"span","c":["c"]}]},"loose"]}]}"#,
        &[],
    );
    assert_eq!(
        body(&ir),
        &json!([
            { "t": "text", "c": ["ab", { "t": "span", "c": ["c"] }] },
            { "t": "text", "c": ["loose"] }
        ])
    );
}

#[test]
fn validates_tables_and_data_sets() {
    let table = |rows: &str, data: &str| {
        format!(
            r#"{{"v":1,"pages":[{{"c":[{{"t":"table","columns":[{{"key":"a","header":"A"}},{{"key":"b","header":"B"}}]{data},"c":[{rows}]}}]}}],"data":[{{"rows":[[1,"x"],[2,null]]}}]}}"#
        )
    };
    let ok = json(
        &table(
            r#"{"t":"row","c":[{"t":"cell","c":["1"]},{"t":"cell"}]}"#,
            r#","data":0"#,
        ),
        &[],
    );
    assert_eq!(
        body(&ok)[0]["c"][0]["c"][0]["c"],
        json!([{ "t": "text", "c": ["1"] }])
    );
    let span = json_error(&table(r#"{"t":"row","c":[{"t":"cell"}]}"#, ""));
    assert!(
        span.to_string()
            .contains("row spans 1 columns, table has 2"),
        "{span}"
    );
    let missing = json_error(&table("", r#","data":3"#));
    assert!(
        missing.to_string().contains("data set 3 does not exist"),
        "{missing}"
    );
}

#[test]
fn rejects_unknown_fields_versions_and_misplaced_attributes() {
    let cases = [
        (r#"{"v":2,"pages":[]}"#, "unsupported IR version 2"),
        (
            r#"{"v":1,"pages":[{"c":[{"t":"view","bogus":1}]}]}"#,
            "bogus",
        ),
        (
            r#"{"v":1,"pages":[{"c":[{"t":"view","asset":0}]}]}"#,
            "`asset` is not allowed",
        ),
        (
            r#"{"v":1,"pages":[],"assets":[{"kind":"image"}]}"#,
            "1 assets but 0 buffers",
        ),
    ];
    for (input, expected) in cases {
        let error = json_error(input);
        assert!(
            error.to_string().contains(expected),
            "`{input}` produced `{error}`, expected `{expected}`"
        );
    }
}
