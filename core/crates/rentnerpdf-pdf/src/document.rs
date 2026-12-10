//! The document: pages in, file bytes out.
//!
//! EXTENSION (stage 6): `set_outline`, `set_metadata`, `set_field_tree`, `set_tag_tree`,
//! `embed_file` and `register_named_destination` store their data in
//! [`Serializer::catalog`](crate::serialize::CatalogParts) and the sections of the
//! serializer; `Serializer::finish` writes them where it names STAGE 6.

use crate::configure::ValidationReport;
use crate::error::Result;
use crate::page::{Page, PageSettings};
use crate::serialize::{SerializeSettings, Serializer};
use crate::surface::Location;

/// A PDF document under construction.
pub struct Document {
    ser: Serializer,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    /// A document with the default settings.
    pub fn new() -> Self {
        Self::new_with(SerializeSettings::default())
    }

    /// A document with the given settings.
    pub fn new_with(settings: SerializeSettings) -> Self {
        Self {
            ser: Serializer::new(settings),
        }
    }

    /// Starts an A4 page.
    pub fn start_page(&mut self) -> Page<'_> {
        self.start_page_with(PageSettings::default())
    }

    /// Starts a page with the given settings. The page is added when it is dropped or
    /// finished.
    pub fn start_page_with(&mut self, settings: PageSettings) -> Page<'_> {
        let index = self.ser.page_infos.len();
        Page::new(&mut self.ser, index, settings)
    }

    /// Associates the following operations with `location`.
    pub fn set_location(&mut self, location: Location) {
        self.ser.location = Some(location);
    }

    /// Removes the location.
    pub fn reset_location(&mut self) {
        self.ser.location = None;
    }

    /// Hands the pages that are waiting for compression to `compress_batch` in one call,
    /// which returns their zlib streams in the same order. Pages are only left waiting after
    /// [`enable_deferred_page_compression`](Self::enable_deferred_page_compression), so a
    /// caller can compress them on several threads.
    pub fn compress_pending_pages(
        &mut self,
        compress_batch: impl FnOnce(&[&[u8]]) -> Vec<Vec<u8>>,
    ) {
        self.ser.compress_pending_pages(compress_batch);
    }

    /// Keeps the content of the following pages uncompressed until
    /// [`compress_pending_pages`](Self::compress_pending_pages) or `finish`.
    pub fn enable_deferred_page_compression(&mut self) {
        self.ser.defer_page_compression = true;
    }

    /// Writes the file. Validation errors fail the call.
    pub fn finish(self) -> Result<Vec<u8>> {
        self.finish_inner(false).map(|(pdf, _)| pdf)
    }

    /// Writes the file and returns the validation errors instead of failing.
    pub fn finish_relaxed(self) -> Result<(Vec<u8>, ValidationReport)> {
        self.finish_inner(true)
    }

    fn finish_inner(mut self, relaxed: bool) -> Result<(Vec<u8>, ValidationReport)> {
        // A document has at least one page.
        if self.ser.page_infos.is_empty() {
            self.start_page();
        }
        self.ser.finish(relaxed)
    }
}

#[cfg(test)]
mod tests;
