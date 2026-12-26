//! Live preview (#315): a compact draw list of laid out pages for a canvas in
//! the browser.
//!
//! The list reuses the layout and display items of the PDF writer, so line and
//! page breaks cannot differ from the export. All drawing decisions stay here;
//! the browser only replays operations. The format is internal and versioned:
//! a client that draws another version gets the PDF.
//!
//! The layout always covers the whole document. Only the requested pages are
//! encoded, and a client names the pages, glyphs and resources it holds, so an
//! edit transfers little more than the pages it changes.

mod color;
mod encode;
mod forms;
mod glyphs;
mod graphic;
mod page;
#[cfg(feature = "viewer")]
mod raster;
mod request;
mod shadow;
mod sink;
#[cfg(test)]
mod tests;

use std::borrow::Cow;

use crate::layout::Purpose;
use crate::progress::Progress;
use crate::{Engine, Error, RenderInput};

use encode::Encoder;
pub use request::PreviewRequest;

/// The version of the draw list this engine writes.
pub const PREVIEW_VERSION: u16 = 2;

impl Engine {
    /// Renders what a live preview needs to show a document: the draw list of
    /// the pages `request` asks for, or the PDF when the client asks for it,
    /// draws another version of the list, or shows content the list cannot
    /// express. A list starts with `RPDL`, a PDF with `%PDF`.
    ///
    /// `request` is the text a client's preview component made; an empty one
    /// asks for every page.
    ///
    /// # Errors
    ///
    /// The errors of [`Engine::render`], except for the rules of PDF standards
    /// and tags, which only an export checks, and
    /// [`ErrorCode::InvalidDocument`](crate::ErrorCode::InvalidDocument) for a
    /// malformed request.
    pub fn render_preview(
        &self,
        mut input: RenderInput<'_>,
        request: &str,
    ) -> Result<Vec<u8>, Error> {
        let request = request::from_text(request)?;
        let Some(request) = PreviewRequest::decode(&request)? else {
            return self.render(input);
        };
        let sources = input.take_assets();
        // One progress for both layouts: the fallback's reports go on
        // where the draw list's stopped.
        let sink = input.progress_sink().cloned();
        let cancel = input.cancel_token().cloned();
        let progress = Progress::new(sink.as_ref(), cancel.as_ref());
        match self.draw_list_with(input.without_assets(), &sources, &request, &progress)? {
            Some(list) => Ok(list),
            None => {
                let assets = sources.into_iter().map(Cow::Owned).collect();
                self.render_input(input, assets, false, &progress)
                    .map(|output| output.pdf)
            }
        }
    }

    /// Lays out a document and returns the draw list of the requested pages.
    /// `None` means that they have content the list cannot express.
    ///
    /// # Errors
    ///
    /// Those of [`Engine::render_preview`] for the document.
    pub fn draw_list(
        &self,
        input: RenderInput<'_>,
        assets: &[Vec<u8>],
        request: &PreviewRequest,
    ) -> Result<Option<Vec<u8>>, Error> {
        let sink = input.progress_sink().cloned();
        let cancel = input.cancel_token().cloned();
        let progress = Progress::new(sink.as_ref(), cancel.as_ref());
        self.draw_list_with(input, assets, request, &progress)
    }

    /// [`Engine::draw_list`], reporting to `progress`: its stages up to the
    /// layout, then [`RenderStage::Done`](crate::RenderStage::Done) once
    /// the list is complete.
    fn draw_list_with(
        &self,
        input: RenderInput<'_>,
        assets: &[Vec<u8>],
        request: &PreviewRequest,
        progress: &Progress,
    ) -> Result<Option<Vec<u8>>, Error> {
        let borrowed = assets
            .iter()
            .map(|source| Cow::Borrowed(source.as_slice()))
            .collect();
        self.with_layout(
            input,
            borrowed,
            Purpose::Preview,
            progress,
            |mut layout, text, _, loaded, document, _| {
                let page_count = layout.page_count();
                let pages = request.pages(page_count);
                let fields = forms::Fields::new(&document.form_fields, &layout, text)?;
                let mut encoder = Encoder::new(text, &loaded, assets, request, &layout);
                let outline = encoder.outline(&std::mem::take(&mut layout.outline));
                encoder.anchors(std::mem::take(&mut layout.anchors));
                layout.paint_pages(text, &pages, |index, page| {
                    encoder.page(index, page, &fields)
                })?;
                let list = encoder.finish(&outline);
                if list.is_some() {
                    text.progress.done(page_count);
                }
                Ok(list)
            },
        )
    }
}
