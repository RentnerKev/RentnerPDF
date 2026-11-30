//! Node-API binding for the Spike E decoders (Node.js and Bun).

use std::time::Instant;

use napi::bindgen_prelude::Uint8Array;
use napi_derive::napi;
use rpdf_spike_markup::{Document, Error};

/// Size counters plus the time spent inside Rust.
#[napi(object)]
pub struct IrStats {
    /// Page count.
    pub pages: u32,
    /// Node count including anonymous text nodes.
    pub nodes: u32,
    /// UTF-8 bytes of text runs.
    pub text_bytes: u32,
    /// Rows across data sets.
    pub data_rows: u32,
    /// Asset count.
    pub assets: u32,
    /// Microseconds spent decoding and normalizing inside Rust.
    pub rust_micros: f64,
}

fn to_napi(error: Error) -> napi::Error {
    napi::Error::from_reason(error.to_string())
}

fn lengths(assets: &[Uint8Array]) -> Vec<usize> {
    assets.iter().map(|asset| asset.len()).collect()
}

fn stats(document: &Document, started: Instant) -> IrStats {
    let stats = document.stats();
    let clamp = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
    IrStats {
        pages: clamp(stats.pages),
        nodes: clamp(stats.nodes),
        text_bytes: clamp(stats.text_bytes),
        data_rows: clamp(stats.data_rows),
        assets: clamp(stats.assets),
        rust_micros: started.elapsed().as_secs_f64() * 1e6,
    }
}

/// Parses React markup plus its side channel and returns size counters.
#[napi]
pub fn parse_markup(
    markup: Uint8Array,
    side_channel: String,
    assets: Vec<Uint8Array>,
) -> napi::Result<IrStats> {
    let started = Instant::now();
    let document = rpdf_spike_markup::parse_markup(&markup, &side_channel, &lengths(&assets))
        .map_err(to_napi)?;
    Ok(stats(&document, started))
}

/// Parses React markup plus its side channel and returns canonical IR JSON.
#[napi]
pub fn parse_markup_to_json(
    markup: Uint8Array,
    side_channel: String,
    assets: Vec<Uint8Array>,
) -> napi::Result<String> {
    rpdf_spike_markup::parse_markup(&markup, &side_channel, &lengths(&assets))
        .map(|document| document.to_canonical_json())
        .map_err(to_napi)
}

/// Decodes a JSON IR document and returns size counters.
#[napi]
pub fn decode_ir_json(json: String, assets: Vec<Uint8Array>) -> napi::Result<IrStats> {
    let started = Instant::now();
    let document = rpdf_spike_markup::decode_json(&json, &lengths(&assets)).map_err(to_napi)?;
    Ok(stats(&document, started))
}

/// Decodes a JSON IR document and returns canonical IR JSON.
#[napi]
pub fn decode_ir_json_to_json(json: String, assets: Vec<Uint8Array>) -> napi::Result<String> {
    rpdf_spike_markup::decode_json(&json, &lengths(&assets))
        .map(|document| document.to_canonical_json())
        .map_err(to_napi)
}
