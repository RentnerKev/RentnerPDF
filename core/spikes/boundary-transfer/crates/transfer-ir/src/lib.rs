//! Spike C (D-06): one prototype document IR and the decoders that compete
//! for the JavaScript → Rust boundary.
//!
//! Every transfer format decodes into the same [`Document`] types, so layout
//! never knows how a document arrived. Strings borrow from the input buffers
//! wherever the format allows it.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// The decoder-less build only exists to measure the WASM size baseline.
#![cfg_attr(
    not(any(feature = "json", feature = "binary", feature = "msgpack")),
    allow(dead_code)
)]

#[cfg(any(feature = "columnar", feature = "binary"))]
mod buffers;
mod consume;
mod cow;
mod error;
mod ir;
#[cfg(any(feature = "json", feature = "msgpack"))]
mod wire;

#[cfg(feature = "binary")]
mod binary;
#[cfg(feature = "columnar")]
mod columnar;
#[cfg(feature = "json")]
mod json;
#[cfg(feature = "msgpack")]
mod msgpack;

pub use consume::{Summary, consume};
pub use error::DecodeError;
pub use ir::{
    Align, Column, ColumnValues, Document, Element, Kind, Node, Role, Style, Table, Text,
};

#[cfg(feature = "binary")]
pub use binary::{BINARY_MAGIC, BINARY_VERSION, decode_binary};
#[cfg(feature = "columnar")]
pub use columnar::{Channel, decode_columnar};
#[cfg(feature = "json")]
pub use json::decode_json;
#[cfg(feature = "json-parsers")]
pub use json::{decode_json_simd, decode_json_sonic};
#[cfg(feature = "msgpack")]
pub use msgpack::decode_msgpack;
