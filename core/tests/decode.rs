mod common;

use common::{assert_error, engine, engine_options, fixture, render_error};
use rentnerpdf::ir::{Document, Node, TextContent, TextPart};
use rentnerpdf::{Engine, EngineOptions, Error, ErrorCode, Limits};

fn limited(limits: Limits) -> Engine {
    Engine::new(EngineOptions {
        limits,
        ..engine_options()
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
fn malformed_buffered_values_report_syntax_before_total_depth() {
    let node = |value| {
        format!(r#"{{"v":1,"pages":[{{"children":[{{"extra":{value},"t":"text","text":"x"}}]}}]}}"#)
    };
    let nested = |value| format!("{}{value}{}", "[".repeat(123), "]".repeat(123));
    let malformed = render_error(&node(nested(r#""\q""#)));
    assert_eq!(malformed.code(), ErrorCode::InvalidDocument);
    assert!(malformed.message().starts_with("invalid escape"));
    let too_deep = render_error(&node(nested("null")));
    assert_eq!(too_deep.code(), ErrorCode::InvalidDocument);
    assert!(too_deep.message().starts_with("recursion limit exceeded"));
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

#[test]
fn inline_spans_decode_with_early_and_late_tags_and_nested_fields() {
    let document = Document::from_json(
        br#"{"v":1,"pages":[{"children":[{"t":"text","text":["See ",
        {"t":"span","className":"font-bold","text":["page ",
        {"text":[{"t":"pageNumber"}],"lang":"en","t":"span"}]},"."]}]}]}"#,
    )
    .expect("document with mixed text and spans");
    let Node::Text(text) = &document.pages[0].children[0] else {
        panic!("expected text node");
    };
    assert_eq!(text.text.literal(), "See page .");
    assert!(text.text.has_fields());
    let TextContent::Parts(parts) = &text.text else {
        panic!("expected text parts");
    };
    let TextPart::Span(span) = &parts[1] else {
        panic!("expected inline span");
    };
    assert_eq!(span.class_name.as_deref(), Some("font-bold"));
    let TextContent::Parts(parts) = &span.text else {
        panic!("expected span parts");
    };
    let TextPart::Span(span) = &parts[1] else {
        panic!("expected nested span");
    };
    assert_eq!(span.lang.as_deref(), Some("en"));
}

#[test]
fn inline_links_and_page_references_are_validated_at_nested_paths() {
    let cases = [
        (
            r#"{"t":"text","text":[{"t":"span","text":"link","href":"javascript:alert(1)"}]}"#,
            "pages[0].children[0].text[0].href",
        ),
        (
            r##"{"t":"text","text":[{"t":"span","text":"link","href":"#missing"}]}"##,
            "pages[0].children[0].text[0].href",
        ),
        (
            r#"{"t":"text","text":[{"t":"span","text":[{"t":"pageReference","target":"missing"}]}]}"#,
            "pages[0].children[0].text[0].text[0].target",
        ),
        (
            r#"{"t":"text","text":[{"t":"span","href":"https://example.com","text":[{"t":"span","href":"https://example.org","text":"nested"}]}]}"#,
            "pages[0].children[0].text[0].text[0].href",
        ),
        (
            r#"{"t":"view","href":"https://example.com","children":[{"t":"text","text":[{"t":"span","href":"https://example.org","text":"nested"}]}]}"#,
            "pages[0].children[0].children[0].text[0].href",
        ),
    ];
    for (node, path) in cases {
        let error = render_error(&format!(r#"{{"v":1,"pages":[{{"children":[{node}]}}]}}"#));
        assert_error(&error, ErrorCode::InvalidDocument, path);
    }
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
            concat!(
                r#""children":["#,
                r#"{"t":"row","children":[{"t":"cell","rowSpan":2,"colSpan":600}]},"#,
                r#"{"t":"row","children":[{"t":"cell","colSpan":600}]},"#,
                r#"{"t":"row","children":[{"t":"cell","colSpan":0}]}]"#,
            ),
            ErrorCode::InvalidDocument,
            "pages[0].children[1].children[2].children[0].colSpan",
        ),
    ];
    for (table, code, path) in cases {
        let error = table_error(table);
        assert_eq!(error.code(), code, "{table}: {error}");
        assert_eq!(error.path(), Some(path), "{table}: {error}");
    }
}

#[test]
fn table_row_spans_can_make_the_grid_wider_than_any_row() {
    let error = table_error(concat!(
        r#""children":["#,
        r#"{"t":"row","header":true,"children":[{"t":"cell","rowSpan":2,"colSpan":600}]},"#,
        r#"{"t":"row","children":[{"t":"cell","colSpan":1000}]},"#,
        r#"{"t":"row","header":true,"children":[{"t":"cell","colSpan":600}]}]"#,
    ));
    assert_error(&error, ErrorCode::LimitExceeded, "pages[0].children[1]");
    assert_eq!(error.message(), "table has 1200 columns, the limit is 1000");
}

#[test]
fn table_row_spans_end_at_section_boundaries() {
    let input = concat!(
        r#"{"v":1,"pages":[{"children":[{"t":"table","children":["#,
        r#"{"t":"row","header":true,"children":[{"t":"cell","rowSpan":3,"colSpan":600}]},"#,
        r#"{"t":"row","children":[{"t":"cell","rowSpan":2,"colSpan":1000}]},"#,
        r#"{"t":"row","footer":true,"children":[{"t":"cell","colSpan":1000}]},"#,
        r#"{"t":"row","header":true,"children":[{"t":"cell","colSpan":400}]}]}]}]}"#,
    );
    engine()
        .render(input.as_bytes())
        .expect("spans do not widen the following section");
}

#[test]
fn table_class_strings_count_against_the_class_limits() {
    let error = limited(Limits {
        max_classes: 2,
        ..Limits::default()
    })
    .render(br#"{"v":1,"pages":[{"children":[{"t":"table","cellClassName":"a\u00a0b\u2003c"}]}]}"#)
    .expect_err("too many classes");
    assert_error(
        &error,
        ErrorCode::LimitExceeded,
        "pages[0].children[0].cellClassName",
    );
    assert_eq!(error.message(), "className has 3 classes, the limit is 2");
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
    assert_error(
        &error,
        ErrorCode::LimitExceeded,
        "pages[0].children[0].children[0].children[1]",
    );
}

#[test]
fn legacy_ir_version_is_rejected_with_its_path() {
    let error = render_error(r#"{"v":0,"pages":[]}"#);
    assert_error(&error, ErrorCode::InvalidDocument, "v");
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

    for (json, path) in [
        (
            r#"{"v":1,"pages":[{"header":null,"children":[]}]}"#,
            "pages[0].header",
        ),
        (r#"{"v":1,"pages":[{"header":null}]}"#, "pages[0].header"),
        (r#"{"v":1,"pages":[{"size":"Bogus"}]}"#, "pages[0].size"),
    ] {
        assert_eq!(render_error(json).path(), Some(path));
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
    // The current version keeps the precise field error and its path.
    let current = render_error(r#"{"v":1,"pages":[],"futureField":true}"#);
    assert_eq!(current.path(), Some("futureField"));
    assert!(current.message().contains("futureField"), "{current}");
    // A version that is no number is a plain decoding error.
    let text = render_error(r#"{"v":"1","pages":[]}"#);
    assert_eq!(
        text.message(),
        "invalid value \"1\", expected a whole number"
    );
    assert_eq!(text.path(), Some("v"));
}

#[test]
fn legacy_positional_form_fields_and_unit_enum_maps_render_like_named_ir() {
    let named = concat!(
        r#"{"v":1,"pages":[{"children":[{"t":"table","children":["#,
        r#"{"t":"row","header":true,"children":[{"t":"cell","scope":"col","children":[{"t":"text","text":"Heading"}]}]}]}]}],"#,
        r#""formFields":[{"type":"text","name":"field","label":"Field","page":1,"rect":{"x":8,"y":8,"width":100,"height":24},"value":"ok"}]}"#,
    );
    let legacy = concat!(
        r#"{"v":1,"pages":[{"children":[{"t":"table","children":["#,
        r#"{"t":"row","header":true,"children":[{"t":"cell","scope":{"col":null},"children":[{"t":"text","text":"Heading"}]}]}]}]}],"#,
        r#""formFields":[["text","field","Field",1,[8,8,100,24],"ok"]]}"#,
    );
    let engine = engine();
    let named_pdf = engine.render(named.as_bytes()).expect("named IR");
    let legacy_pdf = engine
        .render(legacy.as_bytes())
        .expect("legacy positional form field");
    assert_eq!(legacy_pdf, named_pdf);

    // Positional Document and Page can omit trailing fields with defaults.
    let positional = engine.render(b"[1,{},[[]]]").expect("legacy positional IR");
    let named = engine
        .render(br#"{"v":1,"pages":[{}]}"#)
        .expect("named IR with defaults");
    assert_eq!(positional, named);

    // New fields are behind those that a list could already have.
    let positional = engine
        .render(br#"[1,["T","A","S",[],"en","ltr","app","2026-12-01",[]],[[]]]"#)
        .expect("legacy positional metadata");
    let named = engine
        .render(br#"{"v":1,"meta":{"title":"T","author":"A","subject":"S","lang":"en","dir":"ltr","creator":"app","creationDate":"2026-12-01"},"pages":[{}]}"#)
        .expect("named metadata");
    assert_eq!(positional, named);
}

#[test]
fn maximum_legacy_version_wins_over_earlier_unknown_fields_and_duplicates_are_data_errors() {
    let newer = render_error(r#"{"futureField":true,"v":18446744073709551615,"pages":[]}"#);
    assert_error(&newer, ErrorCode::InvalidDocument, "v");
    assert_eq!(
        newer.message(),
        "IR version 18446744073709551615 is not supported, this engine reads version 1"
    );

    let duplicate = render_error(r#"{"v":1,"v":2,"pages":[]}"#);
    assert_error(&duplicate, ErrorCode::InvalidDocument, "v");
    assert!(
        duplicate.message().contains("duplicate field `v`"),
        "{duplicate}"
    );
}

#[test]
fn decoding_errors_name_the_path_of_nested_fields() {
    let cases = [
        // Unknown fields, in nodes, tables, rows and cells.
        (
            r#"{"v":1,"pages":[{"children":[{"t":"text","text":"x"},{"t":"view","children":[{"t":"text","text":"y","colour":"red"}]}]}]}"#,
            "unknown field `colour`",
            "pages[0].children[1].children[0].colour",
        ),
        (
            r#"{"v":1,"pages":[{"children":[{"t":"table","children":[{"t":"row","children":[{"t":"cell"},{"t":"cell","children":[{"t":"view","rowspan":2}]}]}]}]}]}"#,
            "unknown field `rowspan`",
            "pages[0].children[0].children[0].children[1].children[0].rowspan",
        ),
        // Wrong types, unknown kinds and null on optional fields.
        (
            r#"{"v":1,"pages":[{"children":[{"t":"view","children":[{"t":"text","text":"x","className":5}]}]}]}"#,
            "invalid value 5, expected a string",
            "pages[0].children[0].children[0].className",
        ),
        (
            r#"{"v":1,"pages":[{"children":[{"t":"view"},{"t":"chart"}]}]}"#,
            "invalid value \"chart\", expected one of \"view\", \"text\"",
            "pages[0].children[1].t",
        ),
        (
            r#"{"v":1,"pages":[{"header":{"t":"view","style":{"width":null,"height":10}}}]}"#,
            "null",
            "pages[0].header.style.width",
        ),
        // Page variants, metadata and nested arrays outside nodes.
        (
            r#"{"v":1,"pages":[{},{"first":{"footer":{"t":"text","text":"x","align":"left"}}}]}"#,
            "unknown field `align`",
            "pages[1].first.footer.align",
        ),
        (
            r#"{"v":1,"meta":{"title":"Invoice","subject":["a"]},"pages":[]}"#,
            "invalid value […], expected a string",
            "meta.subject",
        ),
        // A node without `t` is reported at the node.
        (
            r#"{"v":1,"pages":[{"children":[{"t":"view"},{"text":"x"}]}]}"#,
            "missing field `t`",
            "pages[0].children[1]",
        ),
    ];
    for (input, message, path) in cases {
        let error = render_error(input);
        assert_eq!(error.code(), ErrorCode::InvalidDocument, "{input}: {error}");
        assert!(error.message().contains(message), "{input}: {error}");
        assert_eq!(error.path(), Some(path), "{input}: {error}");
    }
}

#[test]
fn nodes_with_the_kind_after_other_fields_decode_alike() {
    // `t` usually comes first; later, the node is read as a whole and its
    // errors are reported at the node.
    engine()
        .render(br#"{"v":1,"pages":[{"children":[{"children":[{"text":"x","t":"text"}],"className":"p-4","t":"view"}]}]}"#)
        .expect("kind after other fields");
    let error = render_error(
        r#"{"v":1,"pages":[{"children":[{"t":"view"},{"className":"p-4","t":"view","colour":"red"},{"t":"view"}]}]}"#,
    );
    assert!(
        error.message().contains("unknown field `colour`"),
        "{error}"
    );
    assert_eq!(error.path(), Some("pages[0].children[1]"));
    let duplicate = render_error(
        r#"{"v":1,"pages":[{"children":[{"className":"a","className":"b","t":"view"}]}]}"#,
    );
    assert!(
        duplicate.message().contains("duplicate field `className`"),
        "{duplicate}"
    );
}

#[test]
fn malformed_json_has_no_path() {
    let error = render_error("{\"v\":1,\"pages\":[{\"children\":[}]}");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.path(), None, "{error}");
    assert!(error.message().contains("line 1"), "{error}");
}

#[test]
fn custom_page_sizes_must_be_valid_pdf_boxes() {
    let error = render_error(r#"{"v":1,"pages":[{},{"size":{"width":2,"height":100}}]}"#);
    assert_error(&error, ErrorCode::InvalidDocument, "pages[1].size");
    let error = render_error(r#"{"v":1,"pages":[{},{"size":{"width":"1mm","height":"100mm"}}]}"#);
    assert_error(&error, ErrorCode::InvalidDocument, "pages[1].size");
}

#[test]
fn page_sizes_have_names_points_and_units() {
    let media_box = |size: &str| {
        let pdf = engine()
            .render(format!(r#"{{"v":1,"pages":[{{"size":{size}}}]}}"#).as_bytes())
            .expect(size);
        let text = String::from_utf8_lossy(&pdf).into_owned();
        let start = text.find("/MediaBox").expect("a media box");
        let end = start + text[start..].find(']').expect("the end of the media box");
        text[start..end]
            .split([' ', '['])
            .filter_map(|part| part.parse::<f32>().ok())
            .collect::<Vec<_>>()
    };
    let assert_size = |size: &str, (width, height): (f32, f32)| {
        let found = media_box(size);
        assert_eq!(found.len(), 4, "{size}: {found:?}");
        assert!(
            (found[2] - width).abs() < 0.01 && (found[3] - height).abs() < 0.01,
            "{size}: {found:?}"
        );
    };
    let mm = |value: f32| value * 72.0 / 25.4;
    for (name, width, height) in [
        ("A0", 841.0, 1189.0),
        ("A1", 594.0, 841.0),
        ("A2", 420.0, 594.0),
        ("A3", 297.0, 420.0),
        ("A4", 210.0, 297.0),
        ("A5", 148.0, 210.0),
        ("A6", 105.0, 148.0),
        ("B4", 250.0, 353.0),
        ("B5", 176.0, 250.0),
        ("Letter", 215.9, 279.4),
        ("Legal", 215.9, 355.6),
        ("Tabloid", 279.4, 431.8),
    ] {
        assert_size(&format!("\"{name}\""), (mm(width), mm(height)));
    }
    for (size, points) in [
        (
            r#"{"width":"100mm","height":"62mm"}"#,
            (mm(100.0), mm(62.0)),
        ),
        (r#"{"width":"10cm","height":200}"#, (mm(100.0), 200.0)),
        (r#"{"width":"4in","height":"6IN"}"#, (288.0, 432.0)),
        (r#"{"width":"96px","height":" 80.5pt "}"#, (72.0, 80.5)),
    ] {
        assert_size(size, points);
    }
    for edge in [
        "\"10%\"",
        "\"5rem\"",
        "\"100\"",
        "\"100 millimeters\"",
        "\"\"",
        "true",
        "null",
    ] {
        for (size, field) in [
            (format!(r#"{{"width":{edge},"height":100}}"#), "width"),
            (format!(r#"{{"width":100,"height":{edge}}}"#), "height"),
        ] {
            let error = render_error(&format!(r#"{{"v":1,"pages":[{{"size":{size}}}]}}"#));
            assert_error(
                &error,
                ErrorCode::InvalidDocument,
                &format!("pages[0].size.{field}"),
            );
            assert_eq!(
                error.message(),
                format!(
                    r#"invalid value {edge}, expected a number of points or a length such as "100mm" (mm, cm, in, pt or px)"#
                )
            );
        }
    }
}

#[test]
fn invalid_page_sizes_name_the_value_and_the_allowed_sizes() {
    for (size, found) in [
        (r#""A9""#, r#""A9""#),
        (r#""a4""#, r#""a4""#),
        ("210", "210"),
        ("[100,200]", "[…]"),
        ("null", "null"),
    ] {
        let error = render_error(&format!(r#"{{"v":1,"pages":[{{"size":{size}}}]}}"#));
        assert_error(&error, ErrorCode::InvalidDocument, "pages[0].size");
        assert_eq!(
            error.message(),
            format!(
                r#"invalid value {found}, expected one of "A0", "A1", "A2", "A3", "A4", "A5", "A6", "B4", "B5", "Letter", "Legal", "Tabloid" or a size such as {{ width: "100mm", height: "62mm" }}"#
            )
        );
    }
}

/// The people who read these messages wrote a document, not JSON or Rust.
#[test]
fn invalid_values_are_described_in_words() {
    for (field, message) in [
        (
            r#""style":"color:red""#,
            r#"invalid value "color:red", expected an object"#,
        ),
        (
            r#""style":{"width":true}"#,
            r#"invalid value true, expected a number of points or a CSS length such as "10mm""#,
        ),
        (
            r#""style":{"lineHeight":[1.25]}"#,
            r#"invalid value […], expected a number or a CSS length such as "14pt""#,
        ),
        (
            r#""style":{"fontStretch":{"percent":75}}"#,
            r#"invalid value {…}, expected a percentage or a CSS keyword such as "condensed""#,
        ),
        (
            r#""style":{"opacity":"50%"}"#,
            r#"invalid value "50%", expected a number"#,
        ),
        (
            r#""style":{"fontWeight":"bold"}"#,
            r#"invalid value "bold", expected a whole number"#,
        ),
        (
            r#""style":{"fontWeight":1.5}"#,
            "invalid value 1.5, expected a whole number",
        ),
        (
            r#""style":{"fontWeight":70000}"#,
            "invalid value 70000, expected a whole number from 0 to 65535",
        ),
        (
            r#""style":{"color":5}"#,
            "invalid value 5, expected a string",
        ),
        (
            r#""orientation":"quer""#,
            r#"invalid value "quer", expected one of "portrait", "landscape""#,
        ),
        (
            r#""orientation":{}"#,
            r#"invalid value {}, expected one of "portrait", "landscape""#,
        ),
        (
            r#""mirrorMargins":"yes""#,
            r#"invalid value "yes", expected a boolean"#,
        ),
        (
            r#""numbering":{"start":-1}"#,
            "invalid value -1, expected a whole number from 0 to 4294967295",
        ),
        (r#""children":{}"#, "invalid value {…}, expected a list"),
        (
            r#""children":["text"]"#,
            r#"invalid value "text", expected an object"#,
        ),
        (
            r#""children":[{"t":"text","text":7}]"#,
            "invalid value 7, expected a string or a list of strings, placeholders, inline spans and notes",
        ),
        (
            r#""children":[{"t":"view","bookmark":true}]"#,
            "invalid value true, expected false or a bookmark { title, level }",
        ),
        (
            r#""className":"a","children":"A text that is much longer than forty characters""#,
            r#"invalid value "A text that is much longer than forty...", expected a list"#,
        ),
        (
            r#""className":null"#,
            "omit the optional field instead of passing null",
        ),
    ] {
        let error = render_error(&format!(r#"{{"v":1,"pages":[{{{field}}}]}}"#));
        assert_eq!(error.code(), ErrorCode::InvalidDocument);
        assert!(
            error.message().starts_with(message),
            "{field}: {error}, expected {message}"
        );
        assert!(!error.message().contains(" line "), "{error}");
    }
}

#[test]
fn node_count_and_depth_limits_report_the_first_offending_node() {
    let nodes = limited(Limits {
        max_nodes: 2,
        ..Limits::default()
    })
    .render(br#"{"v":1,"pages":[{"children":[{"t":"view"},{"t":"view"},{"t":"view"}]}]}"#)
    .expect_err("too many nodes");
    assert_error(&nodes, ErrorCode::LimitExceeded, "pages[0].children[2]");

    let depth = limited(Limits {
        max_depth: 2,
        ..Limits::default()
    })
    .render(br#"{"v":1,"pages":[{"children":[{"t":"view","children":[{"t":"view","children":[{"t":"view"}]}]}]}]}"#)
    .expect_err("too deep");
    assert_error(
        &depth,
        ErrorCode::LimitExceeded,
        "pages[0].children[0].children[0].children[0]",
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

#[test]
fn object_keys_that_look_like_path_syntax_remain_fields() {
    for (name, path) in [("", "pages[0]."), ("[0]", "pages[0].[0]")] {
        let input = format!(r#"{{"v":1,"pages":[{{"{name}":true}}]}}"#);
        let error = render_error(&input);
        assert_error(&error, ErrorCode::InvalidDocument, path);
    }
}
