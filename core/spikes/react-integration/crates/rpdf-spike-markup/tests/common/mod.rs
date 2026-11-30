//! Helpers shared by the integration tests.

#![allow(dead_code)]

use rpdf_spike_markup::{Error, decode_json, parse_markup};
use serde_json::Value;

/// Parses markup without side-channel data and returns canonical IR JSON.
pub fn markup(markup: &str) -> Value {
    markup_with(markup, "", &[])
}

/// Parses markup with a side channel and asset buffer lengths.
pub fn markup_with(markup: &str, side: &str, assets: &[usize]) -> Value {
    let document = parse_markup(markup.as_bytes(), side, assets).expect("markup parses");
    serde_json::from_str(&document.to_canonical_json()).expect("canonical JSON")
}

/// Parses markup and returns the error.
pub fn markup_error(markup: &str) -> Error {
    parse_markup(markup.as_bytes(), "", &[]).expect_err("markup must be rejected")
}

/// Decodes JSON IR and returns canonical IR JSON.
pub fn json(json: &str, assets: &[usize]) -> Value {
    let document = decode_json(json, assets).expect("JSON decodes");
    serde_json::from_str(&document.to_canonical_json()).expect("canonical JSON")
}

/// Decodes JSON IR and returns the error.
pub fn json_error(json: &str) -> Error {
    decode_json(json, &[]).expect_err("JSON must be rejected")
}

/// Wraps page content in a one-page document.
pub fn page(content: &str) -> String {
    format!("<rpdf-document><rpdf-page>{content}</rpdf-page></rpdf-document>")
}

/// Returns the flow content of the first page.
pub fn body(ir: &Value) -> &Value {
    &ir["pages"][0]["c"]
}
