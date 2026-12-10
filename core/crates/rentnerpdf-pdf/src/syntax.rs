//! The PDF objects, cross-references, stream filters and page tree used by the letterhead importer.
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
mod xref;

use std::sync::Arc;

pub use content::content_work;
pub use decode::{Filter, Params as FilterParams, Refusal, MAX_PREDICTOR_ROW};
pub use filters::stage as decode_filter;
pub use model::{parse_work, ParseWork};
#[doc(hidden)]
pub use page::{import_dict_key, import_resources};
pub use page::{Page, Rect};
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
