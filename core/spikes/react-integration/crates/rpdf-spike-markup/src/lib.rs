//! Spike E prototype: turns the two React-integration inputs into one IR.
//!
//! - [`decode_json`] reads the JSON IR produced by the own JSX runtime and the
//!   element walker (paths A and B).
//! - [`parse_markup`] reads the restricted custom-element markup that React's
//!   `react-dom/static` renderer produces (path D), plus the side channel for
//!   table data and asset metadata.
//!
//! Both decoders build the same [`ir::Document`] and run the same
//! normalization and validation pass, so layout code would never know which
//! authoring path produced a document.

pub mod error;
pub mod ir;
pub mod markup;
pub mod style;

pub use error::{Error, ErrorCode};
pub use ir::{Document, Stats};

/// Decodes a JSON IR document and normalizes it.
///
/// `asset_lengths` holds the byte length of every asset buffer that travels
/// next to the JSON; the IR references assets by index only.
pub fn decode_json(json: &str, asset_lengths: &[usize]) -> Result<Document, Error> {
    let mut document = ir::decode::document_from_json(json)?;
    ir::attach_assets(&mut document, asset_lengths)?;
    ir::normalize::normalize(&mut document)?;
    Ok(document)
}

/// Parses React static-render markup and its side channel into the IR.
///
/// `side_channel` is the JSON-encoded per-render registry
/// (`{ "data": [...], "assets": [...] }`); binary assets and large table data
/// never travel through the markup.
pub fn parse_markup(
    markup: &[u8],
    side_channel: &str,
    asset_lengths: &[usize],
) -> Result<Document, Error> {
    let mut document = markup::parse(markup)?;
    let side = ir::decode::side_channel_from_json(side_channel)?;
    document.data = side.data;
    document.assets = side.assets;
    ir::attach_assets(&mut document, asset_lengths)?;
    ir::normalize::normalize(&mut document)?;
    Ok(document)
}
