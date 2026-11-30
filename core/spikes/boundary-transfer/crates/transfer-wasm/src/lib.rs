//! Spike C: wasm-bindgen entry points for each transfer candidate.
//!
//! Names match the Node-API binding so one TypeScript interface drives both.
//! `&str` parameters are encoded from UTF-16 into linear memory by the
//! wasm-bindgen glue (`TextEncoder.encodeInto`); slices are copied in.

use transfer_ir::{Document, consume};
use wasm_bindgen::prelude::wasm_bindgen;

#[cfg(feature = "binary")]
use transfer_ir::decode_binary;
#[cfg(feature = "json")]
use transfer_ir::decode_json;
#[cfg(feature = "msgpack")]
use transfer_ir::decode_msgpack;
#[cfg(feature = "columnar")]
use transfer_ir::{Channel, decode_columnar};
#[cfg(any(feature = "json", feature = "binary", feature = "msgpack"))]
use {transfer_ir::DecodeError, wasm_bindgen::prelude::JsError};

#[cfg(any(feature = "json", feature = "binary", feature = "msgpack"))]
fn checksum(document: Result<Document<'_>, DecodeError>) -> Result<f64, JsError> {
    document
        .map(|document| consume(&document).checksum())
        .map_err(|error| JsError::new(&error.to_string()))
}

#[cfg(any(feature = "json", feature = "binary", feature = "msgpack"))]
fn size(bytes: usize) -> u32 {
    u32::try_from(bytes).unwrap_or(u32::MAX)
}

/// Baseline for code-size measurements: the consumer without any decoder.
#[wasm_bindgen(js_name = consumeEmpty)]
#[must_use]
pub fn consume_empty() -> f64 {
    consume(&Document {
        version: 1,
        title: None,
        pages: Vec::new(),
    })
    .checksum()
}

#[cfg(feature = "json")]
#[wasm_bindgen(js_name = jsonCross)]
#[must_use]
pub fn json_cross(json: &str) -> u32 {
    size(json.len())
}

#[cfg(feature = "json")]
#[wasm_bindgen(js_name = jsonDecode)]
pub fn json_decode(json: &str) -> Result<f64, JsError> {
    checksum(decode_json(json))
}

/// JSON pre-encoded to UTF-8 in JavaScript; copied into linear memory.
#[cfg(feature = "json")]
#[wasm_bindgen(js_name = jsonBytesCross)]
#[must_use]
pub fn json_bytes_cross(json: &[u8]) -> u32 {
    size(json.len())
}

#[cfg(feature = "json")]
#[wasm_bindgen(js_name = jsonBytesDecode)]
pub fn json_bytes_decode(json: &[u8]) -> Result<f64, JsError> {
    let json = std::str::from_utf8(json).map_err(|error| JsError::new(&error.to_string()))?;
    checksum(decode_json(json))
}

#[cfg(feature = "columnar")]
#[wasm_bindgen(js_name = columnarCross)]
#[must_use]
pub fn columnar_cross(json: &str, text: &[u8], ends: &[u32], numbers: &[f64]) -> u32 {
    size(json.len() + text.len() + ends.len() * 4 + numbers.len() * 8)
}

#[cfg(feature = "columnar")]
#[wasm_bindgen(js_name = columnarDecode)]
pub fn columnar_decode(
    json: &str,
    text: &[u8],
    ends: &[u32],
    numbers: &[f64],
) -> Result<f64, JsError> {
    let channel =
        Channel::new(text, ends, numbers).map_err(|error| JsError::new(&error.to_string()))?;
    checksum(decode_columnar(json, &channel))
}

#[cfg(feature = "binary")]
#[wasm_bindgen(js_name = binaryCross)]
#[must_use]
pub fn binary_cross(bytes: &[u8]) -> u32 {
    size(bytes.len())
}

#[cfg(feature = "binary")]
#[wasm_bindgen(js_name = binaryDecode)]
pub fn binary_decode(bytes: &[u8]) -> Result<f64, JsError> {
    checksum(decode_binary(bytes))
}

#[cfg(feature = "msgpack")]
#[wasm_bindgen(js_name = msgpackCross)]
#[must_use]
pub fn msgpack_cross(bytes: &[u8]) -> u32 {
    size(bytes.len())
}

#[cfg(feature = "msgpack")]
#[wasm_bindgen(js_name = msgpackDecode)]
pub fn msgpack_decode(bytes: &[u8]) -> Result<f64, JsError> {
    checksum(decode_msgpack(bytes))
}

/// Decodes one document in every format and returns the first format whose
/// IR differs from the JSON result, or `undefined` when all are equal.
#[cfg(all(feature = "columnar", feature = "binary", feature = "msgpack"))]
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn verify(
    json: &str,
    columnar_json: &str,
    text: &[u8],
    ends: &[u32],
    numbers: &[f64],
    binary: &[u8],
    msgpack: &[u8],
) -> Result<Option<String>, JsError> {
    let to_js = |error: DecodeError| JsError::new(&error.to_string());
    let expected = decode_json(json).map_err(to_js)?;
    let channel = Channel::new(text, ends, numbers).map_err(to_js)?;
    let candidates = [
        ("columnar", decode_columnar(columnar_json, &channel)),
        ("binary", decode_binary(binary)),
        ("msgpack", decode_msgpack(msgpack)),
    ];
    for (name, document) in candidates {
        if document.map_err(to_js)? != expected {
            return Ok(Some(name.to_owned()));
        }
    }
    Ok(None)
}
