//! Candidate a: `JSON.stringify` → serde_json with borrowed strings.

use serde::de::DeserializeSeed;

use crate::error::DecodeError;
use crate::ir::Document;
use crate::wire::{ColumnSource, Context, DocumentSeed};

/// Decodes a JSON document; strings without escapes borrow from `json`.
///
/// # Errors
///
/// Returns [`DecodeError`] for malformed JSON or an invalid document.
pub fn decode_json(json: &str) -> Result<Document<'_>, DecodeError> {
    decode_with(json, None)
}

pub(crate) fn decode_with<'de>(
    json: &'de str,
    source: Option<&dyn ColumnSource<'de>>,
) -> Result<Document<'de>, DecodeError> {
    let mut deserializer = serde_json::Deserializer::from_str(json);
    let document = DocumentSeed(Context { source })
        .deserialize(&mut deserializer)
        .map_err(|error| DecodeError::new(error.to_string()))?;
    deserializer
        .end()
        .map_err(|error| DecodeError::new(error.to_string()))?;
    Ok(document)
}

/// Same decoder on sonic-rs (SIMD JSON parser) instead of serde_json.
///
/// # Errors
///
/// Returns [`DecodeError`] for malformed JSON or an invalid document.
#[cfg(feature = "json-parsers")]
pub fn decode_json_sonic(json: &str) -> Result<Document<'_>, DecodeError> {
    let mut deserializer = sonic_rs::Deserializer::from_str(json);
    let document = DocumentSeed(Context { source: None })
        .deserialize(&mut deserializer)
        .map_err(|error| DecodeError::new(error.to_string()))?;
    deserializer
        .end()
        .map_err(|error| DecodeError::new(error.to_string()))?;
    Ok(document)
}

/// Same decoder on simd-json, which parses (and unescapes) in place.
///
/// # Errors
///
/// Returns [`DecodeError`] for malformed JSON or an invalid document.
#[cfg(feature = "json-parsers")]
pub fn decode_json_simd(json: &mut [u8]) -> Result<Document<'_>, DecodeError> {
    let mut deserializer = simd_json::Deserializer::from_slice(json)
        .map_err(|error| DecodeError::new(error.to_string()))?;
    DocumentSeed(Context { source: None })
        .deserialize(&mut deserializer)
        .map_err(|error| DecodeError::new(error.to_string()))
}
