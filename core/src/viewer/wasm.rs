//! A single document and frame per WebAssembly instance. The host writes
//! only the returned input range and reads the frame pixels. The next
//! input request, upload, open or close invalidates the input range. A render,
//! successful open, release or close invalidates the frame range.
//! A content request, successful open, release or close invalidates the
//! content range.
//!
//! Each browser module links only what it needs, so that the first page of a
//! PDF waits for little code: the reader shows PDFs, the layout module lays
//! out documents, and the writer saves the changes to a PDF. Images that the
//! reader does not decode itself are in [`image_module`](super::image_module).

#[cfg(rentnerpdf_layout_viewer)]
mod layout;
#[cfg(not(rentnerpdf_viewer_writer))]
mod pages;
#[cfg(not(any(rentnerpdf_layout_viewer, rentnerpdf_viewer_writer)))]
mod reader;
#[cfg(rentnerpdf_viewer_writer)]
mod writer;

use std::cell::RefCell;

#[cfg(rentnerpdf_layout_viewer)]
use layout::{Document, Inputs};
#[cfg(not(any(rentnerpdf_layout_viewer, rentnerpdf_viewer_writer)))]
use reader::Inputs;
#[cfg(rentnerpdf_viewer_writer)]
use writer::Inputs;

#[cfg(rentnerpdf_host_images)]
pub(crate) use images::decode_image;

use crate::viewer::{Error, Frame, MAX_FILE_BYTES};
#[cfg(not(rentnerpdf_layout_viewer))]
use crate::{pdf::syntax::take_missing, viewer::Document};

#[cfg(rentnerpdf_host_images)]
mod images;

#[derive(Default)]
struct Runtime {
    input: Option<Vec<u8>>,
    /// What the module takes besides the document.
    inputs: Inputs,
    document: Option<Document>,
    frame: Option<Frame>,
    content: Vec<u8>,
}

impl Runtime {
    fn open(&mut self, document: Result<Document, Error>) -> u32 {
        match document {
            Ok(document) => {
                self.document = Some(document);
                self.frame = None;
                self.content = Vec::new();
                Status::Ok as u32
            }
            Err(error) => Status::from(error) as u32,
        }
    }

    fn set_content(&mut self, result: Result<Vec<u8>, Error>) -> u32 {
        match result {
            Ok(content) => {
                self.content = content;
                Status::Ok as u32
            }
            Err(error) => Status::from(error) as u32,
        }
    }
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

#[repr(u32)]
enum Status {
    Ok = 0,
    InvalidPdf = 1,
    EncryptedPdf = 2,
    PageNotFound = 3,
    InvalidScale = 4,
    Limit = 5,
    Cancelled = 6,
    UnsupportedContent = 7,
    NoInput = 8,
    NoDocument = 9,
    InvalidLayout = 10,
    MissingFormFont = 11,
    MissingFormGlyph = 12,
    FontNotFound = 13,
    UnsupportedFont = 14,
    UnshapedFormText = 15,
}

impl From<Error> for Status {
    fn from(error: Error) -> Self {
        match error {
            Error::InvalidPdf => Self::InvalidPdf,
            Error::InvalidLayout => Self::InvalidLayout,
            Error::EncryptedPdf => Self::EncryptedPdf,
            Error::PageNotFound => Self::PageNotFound,
            Error::InvalidScale => Self::InvalidScale,
            Error::Limit => Self::Limit,
            Error::Cancelled => Self::Cancelled,
            Error::UnsupportedContent => Self::UnsupportedContent,
            Error::MissingFormFont => Self::MissingFormFont,
            Error::MissingFormGlyph => Self::MissingFormGlyph,
            Error::FontNotFound => Self::FontNotFound,
            Error::UnsupportedFont => Self::UnsupportedFont,
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_abi_version() -> u32 {
    6
}

// Layouts are complete, so none of their objects is missing.
#[cfg(rentnerpdf_layout_viewer)]
fn take_missing() -> u32 {
    0
}

#[inline]
fn clear_missing() {
    let _ = take_missing();
}

// Return zero for rejected sizes or allocation failure. The initialized
// input belongs to the runtime until the next request, upload, open, or close.
// A zero-length range still represents an asset slot.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_input(len: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let len = len as usize;
        runtime.input = None;
        let mut input = Vec::new();
        if len > MAX_FILE_BYTES - runtime.inputs.staged_bytes()
            || input.try_reserve_exact(len).is_err()
        {
            return 0;
        }
        if len == 0 {
            runtime.input = Some(Vec::new());
            return 1;
        }
        input.resize(len, 0);
        let pointer = input.as_mut_ptr() as u32;
        runtime.input = Some(input);
        pointer
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_content_ptr() -> u32 {
    RUNTIME.with_borrow(|runtime| {
        if runtime.content.is_empty() {
            0
        } else {
            runtime.content.as_ptr() as u32
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_content_len() -> u32 {
    RUNTIME.with_borrow(|runtime| runtime.content.len() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_release_content() {
    RUNTIME.with_borrow_mut(|runtime| runtime.content = Vec::new());
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_close() {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| *runtime = Runtime::default());
}
