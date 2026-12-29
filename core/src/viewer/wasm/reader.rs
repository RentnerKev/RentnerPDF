//! The reader opens PDFs and shows their pages. It does not need the layout
//! engine, the image decoders of [`image_module`](crate::viewer::image_module),
//! the decryption of [`security_module`](crate::viewer::security_module) or the
//! writer.

use super::pages::render;
use super::{Document, Error, RUNTIME, Status, clear_missing};
use crate::viewer::content;

#[derive(Default)]
pub(super) struct Inputs;

impl Inputs {
    pub(super) fn staged_bytes(&self) -> usize {
        0
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_is_encrypted() -> u32 {
    RUNTIME.with_borrow(|runtime| {
        u32::from(
            runtime
                .document
                .as_ref()
                .is_some_and(Document::is_encrypted),
        )
    })
}

fn open(open: impl FnOnce(Vec<u8>) -> Result<Document, Error>) -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        let Some(input) = runtime.input.take().filter(|input| !input.is_empty()) else {
            return Status::NoInput as u32;
        };
        runtime.open(open(input).inspect(|document| {
            // With a part of the file, this asks for the object it needs.
            document.initial_view();
        }))
    })
}

// With the status `EncryptedPdf`, the host has the security module decrypt
// the file and passes the result to `rpdf_viewer_open_decrypted`.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_open() -> u32 {
    open(Document::open_unencrypted)
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_open_decrypted() -> u32 {
    open(Document::open_decrypted)
}

// A page without its white paper, as a letterhead below other content.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_render_transparent(index: u32, scale: f64) -> u32 {
    render(|document| document.render_page_transparent(index as usize, scale, None))
}

// The XML of an electronic invoice. Without any, the content is empty.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_invoice() -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        runtime.set_content(document.invoice().map(content::invoice::encode))
    })
}

// Bits of the standard fonts that pages used without embedding them and
// without a substitute so far, by slot of `STANDARD_FONT_FILES`.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_missing_fonts() -> u32 {
    RUNTIME.with_borrow(|runtime| {
        runtime
            .document
            .as_ref()
            .map_or(0, Document::missing_standard_fonts)
    })
}

// The input is the substitute for the standard font in `slot`. It stays with
// the open document.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_standard_font(slot: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        match document.add_standard_font(slot as usize, input) {
            Ok(()) => Status::Ok as u32,
            Err(error) => Status::from(error) as u32,
        }
    })
}
