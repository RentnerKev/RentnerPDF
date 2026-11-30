//! Spike C: Node-API entry points for each transfer candidate.
//!
//! `*_cross` functions only receive the payload and report its size, which
//! isolates the boundary cost. `*_decode` functions receive, decode and
//! consume the document and return its checksum.

mod object;

use napi::bindgen_prelude::{Float64ArraySlice, Uint8ArraySlice, Uint32ArraySlice};
use napi_derive::napi;
use transfer_ir::{
    Channel, DecodeError, Document, consume, decode_binary, decode_columnar, decode_json,
    decode_msgpack,
};

use crate::object::{JsDocument, into_document};

fn to_napi(error: impl ToString) -> napi::Error {
    napi::Error::from_reason(error.to_string())
}

fn checksum(document: Result<Document<'_>, DecodeError>) -> napi::Result<f64> {
    document
        .map(|document| consume(&document).checksum())
        .map_err(to_napi)
}

fn size(bytes: usize) -> u32 {
    u32::try_from(bytes).unwrap_or(u32::MAX)
}

#[napi]
#[must_use]
pub fn json_cross(json: String) -> u32 {
    size(json.len())
}

#[napi]
pub fn json_decode(json: String) -> napi::Result<f64> {
    checksum(decode_json(&json))
}

/// JSON pre-encoded to UTF-8 in JavaScript (`TextEncoder.encodeInto`);
/// borrowed without a copy.
#[napi]
#[must_use]
pub fn json_bytes_cross(json: Uint8ArraySlice) -> u32 {
    size(json.len())
}

#[napi]
pub fn json_bytes_decode(json: Uint8ArraySlice) -> napi::Result<f64> {
    let json = std::str::from_utf8(&json).map_err(to_napi)?;
    checksum(decode_json(json))
}

#[napi]
#[must_use]
pub fn columnar_cross(
    json: String,
    text: Uint8ArraySlice,
    ends: Uint32ArraySlice,
    numbers: Float64ArraySlice,
) -> u32 {
    size(json.len() + text.len() + ends.len() * 4 + numbers.len() * 8)
}

#[napi]
pub fn columnar_decode(
    json: String,
    text: Uint8ArraySlice,
    ends: Uint32ArraySlice,
    numbers: Float64ArraySlice,
) -> napi::Result<f64> {
    let channel = Channel::new(&text, &ends, &numbers).map_err(to_napi)?;
    checksum(decode_columnar(&json, &channel))
}

#[napi]
#[must_use]
pub fn binary_cross(bytes: Uint8ArraySlice) -> u32 {
    size(bytes.len())
}

#[napi]
pub fn binary_decode(bytes: Uint8ArraySlice) -> napi::Result<f64> {
    checksum(decode_binary(&bytes))
}

#[napi]
#[must_use]
pub fn msgpack_cross(bytes: Uint8ArraySlice) -> u32 {
    size(bytes.len())
}

#[napi]
pub fn msgpack_decode(bytes: Uint8ArraySlice) -> napi::Result<f64> {
    checksum(decode_msgpack(&bytes))
}

/// Reference: converting the JavaScript tree with napi-rs is the crossing.
#[napi]
#[must_use]
pub fn object_cross(document: JsDocument) -> u32 {
    size(document.pages.len())
}

#[napi]
pub fn object_decode(document: JsDocument) -> napi::Result<f64> {
    into_document(document).map(|document| consume(&document).checksum())
}

/// Decodes one document in every format and reports the first format whose
/// IR differs from the JSON result, or `null` when all are equal.
#[napi]
#[allow(clippy::too_many_arguments)]
pub fn verify(
    json: String,
    columnar_json: String,
    text: Uint8ArraySlice,
    ends: Uint32ArraySlice,
    numbers: Float64ArraySlice,
    binary: Uint8ArraySlice,
    msgpack: Uint8ArraySlice,
    object: JsDocument,
) -> napi::Result<Option<String>> {
    let expected = decode_json(&json).map_err(to_napi)?;
    let channel = Channel::new(&text, &ends, &numbers).map_err(to_napi)?;
    let candidates = [
        (
            "columnar",
            decode_columnar(&columnar_json, &channel).map_err(to_napi),
        ),
        ("binary", decode_binary(&binary).map_err(to_napi)),
        ("msgpack", decode_msgpack(&msgpack).map_err(to_napi)),
        ("object", into_document(object)),
    ];
    for (name, document) in candidates {
        if document? != expected {
            return Ok(Some(name.to_owned()));
        }
    }
    Ok(None)
}
