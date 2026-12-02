//! Limits (D-14) while reading markup: input size, nesting, nodes, pages,
//! attributes.

use rentnerpdf::{Error, ErrorCode, Limits, RenderInput};

use crate::common::engine;
use crate::support::page;

fn decode_with(markup: &str, limits: Limits) -> Result<rentnerpdf::ir::Document, Error> {
    rentnerpdf::markup::to_document(markup.as_bytes(), &limits)
}

#[test]
fn input_size_is_limited() {
    let markup = page("<rpdf-text>Hello</rpdf-text>");
    let limits = Limits {
        max_input_bytes: markup.len() - 1,
        ..Limits::default()
    };
    let error = decode_with(&markup, limits).expect_err("too large");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    let exact = Limits {
        max_input_bytes: markup.len(),
        ..Limits::default()
    };
    decode_with(&markup, exact).expect("at the limit");
}

#[test]
fn nesting_is_limited_while_reading() {
    let nested = |depth: usize| {
        page(&format!(
            "{}{}",
            "<rpdf-view>".repeat(depth),
            "</rpdf-view>".repeat(depth)
        ))
    };
    let limits = Limits {
        max_depth: 10,
        ..Limits::default()
    };
    // Document and page are two levels; views may nest to max_depth + 2.
    decode_with(&nested(12), limits).expect("within the element limit");
    let error = decode_with(&nested(13), limits).expect_err("too deep");
    assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
    // The IR validation still applies the node depth when rendering.
    let error = rentnerpdf::Engine::new(rentnerpdf::EngineOptions {
        limits,
        ..rentnerpdf::EngineOptions::default()
    })
    .expect("engine")
    .render(RenderInput::markup(nested(11).as_bytes()))
    .expect_err("deeper than max_depth");
    assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
}

#[test]
fn deep_markup_never_overflows_the_stack() {
    let depth = 100_000;
    let markup = page(&format!(
        "{}{}",
        "<rpdf-view>".repeat(depth),
        "</rpdf-view>".repeat(depth)
    ));
    let limits = Limits {
        max_depth: usize::MAX,
        ..Limits::default()
    };
    let error = decode_with(&markup, limits).expect_err("too deep");
    assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
    assert!(error.message().contains("256"), "{error}");
    // Unclosed elements are cut off the same way.
    let error = decode_with(&"<rpdf-view>".repeat(depth), limits).expect_err("too deep");
    assert_eq!(error.code(), ErrorCode::InvalidDocument, "{error}");
}

#[test]
fn nodes_are_counted_while_reading() {
    let markup = page(&"<rpdf-text>x</rpdf-text>".repeat(11));
    let limits = Limits {
        max_nodes: 10,
        ..Limits::default()
    };
    let error = decode_with(&markup, limits).expect_err("too many nodes");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert_eq!(error.path(), Some("pages[0].children[10]"));
    let rows = page(&format!(
        "<rpdf-table>{}</rpdf-table>",
        "<rpdf-row><rpdf-cell></rpdf-cell></rpdf-row>".repeat(5)
    ));
    // The table, five rows and five cells.
    decode_with(
        &rows,
        Limits {
            max_nodes: 11,
            ..Limits::default()
        },
    )
    .expect("11 nodes");
    let error = decode_with(
        &rows,
        Limits {
            max_nodes: 10,
            ..Limits::default()
        },
    )
    .expect_err("12 nodes");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
}

#[test]
fn pages_are_counted_while_reading() {
    let markup = format!(
        "<rpdf-document>{}</rpdf-document>",
        "<rpdf-page></rpdf-page>".repeat(4)
    );
    let error = decode_with(
        &markup,
        Limits {
            max_pages: 3,
            ..Limits::default()
        },
    )
    .expect_err("too many pages");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert_eq!(error.path(), Some("pages"));
}

#[test]
fn attributes_per_element_are_limited() {
    let attributes: String = (0..33).map(|index| format!(" a{index}=\"\"")).collect();
    let error = crate::support::error(&page(&format!("<rpdf-view{attributes}></rpdf-view>")));
    assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
}

#[test]
fn rendering_markup_checks_assets_and_fields_like_json() {
    let engine = engine();
    // An asset that does not exist.
    let error = engine
        .render(RenderInput::markup(
            page(r#"<rpdf-image asset="0"></rpdf-image>"#).as_bytes(),
        ))
        .expect_err("missing asset");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.path(), Some("pages[0].children[0].asset"));
    // A field the JSON validation rejects.
    let error = engine
        .render(RenderInput::markup(
            page(r#"<rpdf-view href="javascript:alert(1)"></rpdf-view>"#).as_bytes(),
        ))
        .expect_err("unsafe link");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.path(), Some("pages[0].children[0].href"));
    // Asset bytes count against their limit for markup too.
    let limited = rentnerpdf::Engine::new(rentnerpdf::EngineOptions {
        limits: Limits {
            max_asset_bytes: 3,
            ..Limits::default()
        },
        ..rentnerpdf::EngineOptions::default()
    })
    .expect("engine");
    let error = limited
        .render(RenderInput::markup(page("").as_bytes()).with_assets(vec![vec![0; 4]]))
        .expect_err("assets too large");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    // A JSON document with a channel next to it is an error.
    let error = engine
        .render(
            RenderInput::new(br#"{"v":1,"pages":[{}]}"#)
                .with_channel(rentnerpdf::ir::DataChannel::default()),
        )
        .expect_err("channel next to JSON");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
}
