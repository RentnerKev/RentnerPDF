//! A single document and frame per WebAssembly instance. The host writes
//! only the returned input range and reads the frame pixels. The next
//! input request, upload, open or close invalidates the input range. A render,
//! successful open, release or close invalidates the frame range.
//! A content request, successful open, release or close invalidates the
//! content range.

use std::cell::RefCell;

use crate::viewer::content;
use crate::viewer::layout::MAX_LAYOUT_BUFFERS;
use crate::viewer::{Document, Error, Frame, LayoutDocument, MAX_FILE_BYTES};

#[derive(Default)]
struct Runtime {
    input: Option<Vec<u8>>,
    layout: LayoutInputs,
    document: Option<Source>,
    frame: Option<Frame>,
    content: Vec<u8>,
}

#[derive(Default)]
struct LayoutInputs {
    fonts: Vec<Vec<u8>>,
    assets: Vec<Vec<u8>>,
    bytes: usize,
}

enum Source {
    Pdf(Document),
    Layout(LayoutDocument),
}

impl Source {
    fn page_count(&self) -> usize {
        match self {
            Self::Pdf(document) => document.page_count(),
            Self::Layout(document) => document.page_count(),
        }
    }

    fn page_size(&self, index: usize) -> Option<(f64, f64)> {
        match self {
            Self::Pdf(document) => document.page_size(index),
            Self::Layout(document) => document.page_size(index),
        }
    }

    fn render_page(&self, index: usize, scale: f64) -> Result<Frame, Error> {
        match self {
            Self::Pdf(document) => document.render_page(index, scale, None),
            Self::Layout(document) => document.render_page(index, scale, None),
        }
    }

    fn page_content(&self, index: usize) -> Result<Vec<u8>, Error> {
        let content = match self {
            Self::Pdf(document) => document.page_content(index),
            Self::Layout(document) => document.page_content(index),
        }?;
        content::encode(content)
    }
}

impl Runtime {
    fn open(&mut self, document: Result<Source, Error>) -> u32 {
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

    fn stage(&mut self, font: bool) -> u32 {
        let Some(input) = self.input.take() else {
            return Status::NoInput as u32;
        };
        if self.layout.fonts.len() + self.layout.assets.len() >= MAX_LAYOUT_BUFFERS {
            return Status::Limit as u32;
        }
        if font && input.is_empty() {
            return Status::InvalidLayout as u32;
        }
        self.layout.bytes += input.len();
        if font {
            self.layout.fonts.push(input);
        } else {
            self.layout.assets.push(input);
        }
        Status::Ok as u32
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
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_abi_version() -> u32 {
    2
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
        if len > MAX_FILE_BYTES - runtime.layout.bytes || input.try_reserve_exact(len).is_err() {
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
pub extern "C" fn rpdf_viewer_open() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.layout = LayoutInputs::default();
        let Some(input) = runtime.input.take().filter(|input| !input.is_empty()) else {
            return Status::NoInput as u32;
        };
        runtime.open(Document::open(input).map(Source::Pdf))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_add_font() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| runtime.stage(true))
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_add_asset() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| runtime.stage(false))
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_open_layout() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let layout = std::mem::take(&mut runtime.layout);
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        runtime.open(LayoutDocument::open(input, layout.fonts, layout.assets).map(Source::Layout))
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_page_width(index: u32) -> f64 {
    RUNTIME.with_borrow(|runtime| {
        runtime
            .document
            .as_ref()
            .and_then(|document| document.page_size(index as usize))
            .map_or(0.0, |size| size.0)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_page_height(index: u32) -> f64 {
    RUNTIME.with_borrow(|runtime| {
        runtime
            .document
            .as_ref()
            .and_then(|document| document.page_size(index as usize))
            .map_or(0.0, |size| size.1)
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
        match document.render_page(index as usize, scale) {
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
pub extern "C" fn rpdf_viewer_page_content(index: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        match document.page_content(index as usize) {
            Ok(content) => {
                runtime.content = content;
                Status::Ok as u32
            }
            Err(error) => Status::from(error) as u32,
        }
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
    RUNTIME.with_borrow_mut(|runtime| *runtime = Runtime::default());
}
