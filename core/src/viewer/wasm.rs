//! A single document and frame per WebAssembly instance. The host writes
//! only the returned input range and reads the frame pixels. The next
//! input request, open or close invalidates the input range. A render,
//! successful open, release or close invalidates the frame range.

use std::cell::RefCell;

use crate::viewer::{Document, Error, Frame, MAX_FILE_BYTES};

struct Runtime {
    input: Vec<u8>,
    document: Option<Document>,
    frame: Option<Frame>,
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = const {
        RefCell::new(Runtime { input: Vec::new(), document: None, frame: None })
    };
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
}

impl From<Error> for Status {
    fn from(error: Error) -> Self {
        match error {
            Error::InvalidPdf => Self::InvalidPdf,
            Error::EncryptedPdf => Self::EncryptedPdf,
            Error::PageNotFound => Self::PageNotFound,
            Error::InvalidScale => Self::InvalidScale,
            Error::Limit => Self::Limit,
            Error::Cancelled => Self::Cancelled,
            Error::UnsupportedContent => Self::UnsupportedContent,
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_abi_version() -> u32 {
    1
}

// Return zero for rejected sizes or allocation failure. The initialized
// input belongs to the runtime until the next request, open, or close.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_input(len: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let len = len as usize;
        runtime.input.clear();
        if !(1..=MAX_FILE_BYTES).contains(&len) || runtime.input.try_reserve_exact(len).is_err() {
            return 0;
        }
        runtime.input.resize(len, 0);
        runtime.input.as_mut_ptr() as u32
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_open() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let input = std::mem::take(&mut runtime.input);
        if input.is_empty() {
            return Status::NoInput as u32;
        }
        match Document::open(input) {
            Ok(document) => {
                runtime.document = Some(document);
                runtime.frame = None;
                Status::Ok as u32
            }
            Err(error) => Status::from(error) as u32,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_page_count() -> u32 {
    RUNTIME.with_borrow(|runtime| {
        runtime.document.as_ref().map_or(0, |document| {
            u32::try_from(document.page_count()).unwrap_or(u32::MAX)
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_render(index: u32, scale: f64) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.frame = None;
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        match document.render_page(index as usize, scale, None) {
            Ok(frame) => {
                runtime.frame = Some(frame);
                Status::Ok as u32
            }
            Err(error) => Status::from(error) as u32,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_frame_width() -> u32 {
    RUNTIME.with_borrow(|runtime| runtime.frame.as_ref().map_or(0, Frame::width))
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_frame_height() -> u32 {
    RUNTIME.with_borrow(|runtime| runtime.frame.as_ref().map_or(0, Frame::height))
}

// The host reads width * height * 4 bytes, then releases the frame.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_frame_ptr() -> u32 {
    RUNTIME.with_borrow(|runtime| {
        runtime
            .frame
            .as_ref()
            .map_or(0, |frame| frame.rgba().as_ptr() as u32)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_release_frame() {
    RUNTIME.with_borrow_mut(|runtime| runtime.frame = None);
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_close() {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.input = Vec::new();
        runtime.frame = None;
        runtime.document = None;
    });
}
