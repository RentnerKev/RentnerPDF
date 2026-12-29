//! The PDF objects, cross-references, stream filters and page tree used by the letterhead
//! importer and the page export.
#![deny(
    unused_must_use,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]
#[cfg(test)]
mod tests;

mod content;
mod decode;
mod embed;
mod filters;
mod lexer;
mod meter;
mod model;
pub mod object;
mod page;
mod stream_end;
mod text;
mod xref;

use std::sync::Arc;

pub use content::content_work;
pub(crate) use content::{charge_filters, content_names, decode_content, replace_names};
pub use decode::{Filter, MAX_PREDICTOR_ROW, Params as FilterParams, Refusal};
pub use filters::stage as decode_filter;
pub(crate) use lexer::{Outcome, Span};
pub(crate) use meter::{Exceeded, Meter};
#[cfg(feature = "viewer")]
pub(crate) use model::encrypted_xref_work;
pub use model::{ParseWork, parse_work};
pub use page::{Page, Rect};
pub(crate) use page::{RESOURCE_CATEGORIES, resource_categories};
#[doc(hidden)]
pub use page::{import_dict_key, import_resources};
#[cfg(any(
    not(target_arch = "wasm32"),
    feature = "viewer",
    feature = "letterhead-redraw"
))]
pub(crate) use stream_end::{StreamEnd, StreamEnds};
pub(crate) use text::decode_text;
#[cfg(all(
    feature = "viewer",
    target_arch = "wasm32",
    target_os = "unknown",
    not(rentnerpdf_wasm),
    not(rentnerpdf_layout_viewer),
    not(rentnerpdf_viewer_images),
    not(rentnerpdf_viewer_security)
))]
pub(crate) use xref::take_missing;
#[cfg(feature = "viewer")]
pub(crate) use xref::{EncryptedIndex, has_encryption_trailer, has_missing};
pub use xref::{Index, LoadPdfError};

/// Maximum direct PDF container nesting accepted by the page importer.
pub const IMPORT_MAX_NESTING: usize = 128;

/// A page tree and its indexed, shared source bytes.
pub struct Pdf {
    index: Arc<Index>,
    pages: Vec<Page>,
    version: u8,
}

impl Pdf {
    /// Reads the document index and page tree from shared source bytes.
    pub fn new(source: impl Into<Arc<Vec<u8>>>) -> Result<Self, LoadPdfError> {
        let index = Index::read(source.into())?;
        let root = index
            .get::<object::Dict>(index.root())
            .ok_or(LoadPdfError::Invalid)?;
        let pages = page::read(&index, &root).ok_or(LoadPdfError::Invalid)?;
        let version = root
            .get::<Vec<u8>>(b"Version")
            .as_deref()
            .and_then(version)
            .or_else(|| header_version(index.source()))
            .unwrap_or(10);
        Ok(Self {
            index,
            pages,
            version,
        })
    }

    /// Returns the original document bytes.
    pub fn data(&self) -> &Arc<Vec<u8>> {
        self.index.source()
    }
    /// Returns the pages in page-tree order.
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }
    /// Returns the PDF version as its major and minor decimal digits.
    pub fn version(&self) -> u8 {
        self.version
    }
    /// Returns the index shared by the importer and native drawing adapter.
    pub fn xref(&self) -> &Arc<Index> {
        &self.index
    }
}

fn header_version(data: &[u8]) -> Option<u8> {
    let prefix = &data[..data.len().min(2000)];
    let offset = prefix.windows(5).position(|w| w == b"%PDF-")? + 5;
    version(prefix.get(offset..offset + 3)?)
}

fn version(bytes: &[u8]) -> Option<u8> {
    match bytes {
        [b'1', b'.', digit @ b'0'..=b'7'] => Some(10 + digit - b'0'),
        b"2.0" => Some(20),
        _ => None,
    }
}
