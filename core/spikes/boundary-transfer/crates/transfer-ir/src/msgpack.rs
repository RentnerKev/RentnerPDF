//! Reference only: MessagePack (as written by msgpackr) via rmp-serde.
//! It reuses the serde visitors of the JSON path.

use serde::de::DeserializeSeed;

use crate::error::DecodeError;
use crate::ir::Document;
use crate::wire::{Context, DocumentSeed};

/// Decodes a MessagePack document; strings borrow from `bytes`.
///
/// # Errors
///
/// Returns [`DecodeError`] for malformed MessagePack or an invalid document.
pub fn decode_msgpack(bytes: &[u8]) -> Result<Document<'_>, DecodeError> {
    let mut deserializer = rmp_serde::Deserializer::from_read_ref(bytes);
    DocumentSeed(Context { source: None })
        .deserialize(&mut deserializer)
        .map_err(|error| DecodeError::new(error.to_string()))
}
