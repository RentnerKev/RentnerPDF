//! A single document and frame per WebAssembly instance. The host writes
//! only the returned input range and reads the frame pixels. The next
//! input request, upload, open or close invalidates the input range. A render,
//! successful open, release or close invalidates the frame range.
//! A content request, successful open, release or close invalidates the
//! content range.

use std::cell::RefCell;

use crate::viewer::{Error, Frame, MAX_FILE_BYTES, content};

// PDF files do not need the layout engine, and direct previews do not
// need the PDF reader. Link only the selected source into each binary.
#[cfg(not(rentnerpdf_layout_viewer))]
use crate::viewer::{
    Document,
    content::{annotations, forms, relay::Relay},
};
#[cfg(rentnerpdf_layout_viewer)]
use crate::viewer::{
    LayoutDocument as Document, LayoutFonts,
    content::{relay, shaper::EngineShaper},
    layout::MAX_LAYOUT_BUFFERS,
};

#[cfg(not(rentnerpdf_layout_viewer))]
struct SecretBytes(Vec<u8>);

#[cfg(not(rentnerpdf_layout_viewer))]
impl Drop for SecretBytes {
    fn drop(&mut self) {
        crate::viewer::wipe(&mut self.0);
    }
}

#[derive(Default)]
struct Runtime {
    input: Option<Vec<u8>>,
    #[cfg(not(rentnerpdf_layout_viewer))]
    password: Option<SecretBytes>,
    #[cfg(not(rentnerpdf_layout_viewer))]
    form_font: Option<crate::data::Data>,
    #[cfg(not(rentnerpdf_layout_viewer))]
    supplied_fonts: Vec<crate::data::Data>,
    #[cfg(not(rentnerpdf_layout_viewer))]
    form_text: Vec<u8>,
    #[cfg(not(rentnerpdf_layout_viewer))]
    annotations: Vec<u8>,
    #[cfg(rentnerpdf_layout_viewer)]
    layout: LayoutInputs,
    document: Option<Document>,
    frame: Option<Frame>,
    content: Vec<u8>,
}

#[cfg(rentnerpdf_layout_viewer)]
#[derive(Default)]
struct LayoutInputs {
    fonts: LayoutFonts,
    assets: Vec<Vec<u8>>,
    bytes: usize,
}

impl Runtime {
    fn remaining_bytes(&self) -> usize {
        #[cfg(rentnerpdf_layout_viewer)]
        let staged = self.layout.bytes;
        #[cfg(not(rentnerpdf_layout_viewer))]
        let staged = 0;
        MAX_FILE_BYTES - staged
    }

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

    #[cfg(rentnerpdf_layout_viewer)]
    fn stage(&mut self, kind: Upload) -> u32 {
        let Some(input) = self.input.take() else {
            return Status::NoInput as u32;
        };
        let LayoutInputs {
            fonts,
            assets,
            bytes,
        } = &mut self.layout;
        let count = fonts.fonts.len() + fonts.default_fonts.len() + assets.len();
        if count >= MAX_LAYOUT_BUFFERS {
            return Status::Limit as u32;
        }
        if !matches!(kind, Upload::Asset) && input.is_empty() {
            return Status::InvalidLayout as u32;
        }
        *bytes += input.len();
        match kind {
            Upload::Font => fonts.fonts.push(input),
            Upload::DefaultFont => fonts.default_fonts.push(input),
            Upload::Asset => assets.push(input),
        }
        Status::Ok as u32
    }

    /// Script, language and family names, each ended by a zero byte.
    #[cfg(rentnerpdf_layout_viewer)]
    fn stage_fallback(&mut self) -> u32 {
        let Some(input) = self.input.take() else {
            return Status::NoInput as u32;
        };
        let Ok(text) = String::from_utf8(input) else {
            return Status::InvalidLayout as u32;
        };
        let mut names = text.split_terminator('\0').map(str::to_owned);
        let (Some(script), Some(language)) = (names.next(), names.next()) else {
            return Status::InvalidLayout as u32;
        };
        let rules = &mut self.layout.fonts.fallback;
        if rules.len() >= MAX_LAYOUT_BUFFERS {
            return Status::Limit as u32;
        }
        rules.push(crate::FontFallbackRule {
            script,
            language: (!language.is_empty()).then_some(language),
            families: names.collect(),
        });
        Status::Ok as u32
    }
}

/// What a staged buffer of a layout is.
#[cfg(rentnerpdf_layout_viewer)]
#[derive(Clone, Copy)]
enum Upload {
    Font,
    DefaultFont,
    Asset,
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
    5
}

// Returns and clears the first unresolved object number for range retries.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_take_missing() -> u32 {
    #[cfg(not(rentnerpdf_layout_viewer))]
    {
        crate::pdf::syntax::take_missing()
    }
    #[cfg(rentnerpdf_layout_viewer)]
    {
        0
    }
}

#[inline]
fn clear_missing() {
    #[cfg(not(rentnerpdf_layout_viewer))]
    let _ = crate::pdf::syntax::take_missing();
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
        if len > runtime.remaining_bytes() || input.try_reserve_exact(len).is_err() {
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

#[cfg(not(rentnerpdf_layout_viewer))]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_password() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.password = None;
        let Some(mut input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        if input.len() > 4096 {
            crate::viewer::wipe(&mut input);
            return Status::Limit as u32;
        }
        runtime.password = Some(SecretBytes(input));
        Status::Ok as u32
    })
}

#[cfg(not(rentnerpdf_layout_viewer))]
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

#[cfg(not(rentnerpdf_layout_viewer))]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_open() -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        let password = runtime.password.take();
        let Some(input) = runtime.input.take().filter(|input| !input.is_empty()) else {
            return Status::NoInput as u32;
        };
        let document = if let Some(secret) = password {
            std::str::from_utf8(&secret.0)
                .map_err(|_| Error::EncryptedPdf)
                .and_then(|value| Document::open_with_password(input, value))
        } else {
            Document::open(input)
        };
        runtime.open(document)
    })
}

#[cfg(rentnerpdf_layout_viewer)]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_add_font(is_default: u32) -> u32 {
    let kind = if is_default == 0 {
        Upload::Font
    } else {
        Upload::DefaultFont
    };
    RUNTIME.with_borrow_mut(|runtime| runtime.stage(kind))
}

#[cfg(rentnerpdf_layout_viewer)]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_add_font_fallback() -> u32 {
    RUNTIME.with_borrow_mut(Runtime::stage_fallback)
}

#[cfg(rentnerpdf_layout_viewer)]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_add_asset() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| runtime.stage(Upload::Asset))
}

#[cfg(rentnerpdf_layout_viewer)]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_open_layout() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let layout = std::mem::take(&mut runtime.layout);
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        runtime.open(Document::open_with_fonts(
            input,
            layout.fonts,
            layout.assets,
        ))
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
    render(|document| document.render_page(index as usize, scale, None))
}

// A page without its white paper, as a letterhead below other content.
#[cfg(not(rentnerpdf_layout_viewer))]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_render_transparent(index: u32, scale: f64) -> u32 {
    render(|document| document.render_page_transparent(index as usize, scale, None))
}

fn render(draw: impl FnOnce(&Document) -> Result<Frame, Error>) -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.frame = None;
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        match draw(document) {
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
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        runtime.set_content(
            document
                .page_content(index as usize)
                .and_then(content::encode),
        )
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_outline() -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        runtime.set_content(document.outline_json())
    })
}

// The XML of an electronic invoice. Without any, the content is empty.
#[cfg(not(rentnerpdf_layout_viewer))]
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
#[cfg(not(rentnerpdf_layout_viewer))]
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
#[cfg(not(rentnerpdf_layout_viewer))]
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

// The packaged font, or one that the application supplies for this export.
#[cfg(not(rentnerpdf_layout_viewer))]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_form_font(is_supplied: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        if input.is_empty() || runtime.supplied_fonts.len() >= 64 {
            return Status::Limit as u32;
        }
        if is_supplied == 0 {
            runtime.form_font = Some(input.into());
        } else {
            runtime.supplied_fonts.push(input.into());
        }
        Status::Ok as u32
    })
}

// The answers of `rpdf_viewer_shape`.
#[cfg(not(rentnerpdf_layout_viewer))]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_form_text() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.form_text = runtime.input.take().unwrap_or_default();
        Status::Ok as u32
    })
}

// The highlights and comments that `rpdf_viewer_fill` adds.
#[cfg(not(rentnerpdf_layout_viewer))]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_annotations() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.annotations = runtime.input.take().unwrap_or_default();
        Status::Ok as u32
    })
}

// Ends an export: drops the supplied fonts, the answers and the annotations.
#[cfg(not(rentnerpdf_layout_viewer))]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_release_form() {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.supplied_fonts = Vec::new();
        runtime.form_text = Vec::new();
        runtime.annotations = Vec::new();
    });
}

// With the status `UnshapedFormText`, the content is what the layout module
// has to shape first.
#[cfg(not(rentnerpdf_layout_viewer))]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_fill() -> u32 {
    clear_missing();
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(document) = &runtime.document else {
            return Status::NoDocument as u32;
        };
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        let mut relay = match Relay::with_answers(&runtime.form_text) {
            Ok(relay) => relay,
            Err(error) => return Status::from(error) as u32,
        };
        let output = document.revised_pdf(|revision| {
            forms::export::fill(
                document,
                &input,
                runtime.supplied_fonts.clone(),
                runtime.form_font.clone(),
                &mut relay,
                revision,
            )?;
            annotations::annotate(document, &runtime.annotations, revision)
        });
        let requests = relay.into_requests();
        if output.is_ok() && !requests.is_empty() {
            runtime.content = requests;
            return Status::UnshapedFormText as u32;
        }
        runtime.set_content(output)
    })
}

// Shapes the text of a form for the reader. The input is what its
// `rpdf_viewer_fill` asks for.
#[cfg(rentnerpdf_layout_viewer)]
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_viewer_shape() -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        runtime.content = Vec::new();
        let Some(input) = runtime.input.take() else {
            return Status::NoInput as u32;
        };
        runtime.set_content(relay::answer(&input, &mut EngineShaper::default()))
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
