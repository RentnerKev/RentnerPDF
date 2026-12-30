//! The document: pages in, file bytes out.
//!

use std::sync::Arc;

use crate::buffers::Buffers;
use crate::pdf::configure::{ValidationError, ValidationReport};
use crate::pdf::destination::NamedDestination;
use crate::pdf::embed::EmbeddedFile;
use crate::pdf::error::Result;
use crate::pdf::form::FieldTree;
use crate::pdf::metadata::Metadata;
use crate::pdf::outline::Outline;
use crate::pdf::page::{Page, PageSettings};
use crate::pdf::serialize::{SerializeSettings, Serializer};
use crate::pdf::tagging::TagTree;
use crate::pdf::view::OpeningView;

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

    /// Takes the buffer of the file from `buffers`. Who receives the file can give it back.
    pub(crate) fn set_buffers(&mut self, buffers: Arc<Buffers>) {
        self.ser.buffers = buffers;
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

    /// Sets the metadata of the document: the Info dictionary and the XMP packet.
    pub fn set_metadata(&mut self, metadata: Metadata) {
        self.ser.metadata = Some(metadata);
    }

    /// Sets how a reader opens the document.
    pub fn set_opening_view(&mut self, view: OpeningView) {
        self.ser.opening_view = Some(view);
    }

    /// Sets the outline of the document. An empty outline is ignored unless a validator
    /// requires one.
    pub fn set_outline(&mut self, outline: Outline) {
        let required = self
            .ser
            .settings
            .validators()
            .prohibits(&ValidationError::MissingDocumentOutline)
            .is_some();
        if !outline.is_empty() || required {
            self.ser.outline = Some(outline);
        }
    }

    /// Sets the tag tree. It is ignored if tagging is disabled in the settings.
    pub fn set_tag_tree(&mut self, tag_tree: TagTree) {
        if self.ser.settings.enable_tagging {
            self.ser.tag_tree = Some(tag_tree);
        }
    }

    /// Sets the form fields of the document.
    pub fn set_field_tree(&mut self, field_tree: FieldTree) {
        self.ser.field_tree = Some(field_tree);
    }

    /// Registers a named destination. `None` if the name is taken by another position;
    /// registering a name again with the same position is allowed.
    pub fn register_named_destination(&mut self, destination: NamedDestination) -> Option<()> {
        self.ser.register_named_destination(destination).map(|_| ())
    }

    /// Embeds a file. `None` if a file with the same path is embedded already.
    pub fn embed_file(&mut self, file: EmbeddedFile) -> Option<()> {
        self.ser.embed_file(file)
    }

    /// Hands the pages that are waiting for compression to `compress_batch` in one call,
    /// which returns their zlib streams in the same order. Pages are only left waiting after
    /// [`enable_deferred_page_compression`](Self::enable_deferred_page_compression), so a
    /// caller can compress them on several threads.
    pub fn compress_pending_pages(
        &mut self,
        compress_batch: impl FnOnce(Vec<Arc<Vec<u8>>>) -> Vec<Vec<u8>>,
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

#[cfg(test)]
mod structure_tests;
