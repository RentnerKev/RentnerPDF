//! Bounded page rendering for PDFs and RentnerPDF layouts.

mod canvas;
mod content;
mod layout;
mod raster;
mod security;
#[cfg(all(target_arch = "wasm32", target_os = "unknown", not(rentnerpdf_wasm)))]
#[allow(unsafe_code, reason = "The viewer ABI exports unmangled symbols.")]
mod wasm;

pub use content::{
    FieldOption, FieldRegion, FieldType, LinkDestination, LinkRegion, PageContent, TextRegion,
};
pub use layout::LayoutDocument;

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use crate::geometry::{Affine, Rect};
use crate::interpreter::syntax::{LoadPdfError, Pdf};
use crate::interpreter::{
    Context, InterpreterCache, InterpreterSettings, TransformExt, interpret_page,
};
use crate::pdf::syntax::object::ObjRef;
use crate::pdf::syntax::{
    LoadPdfError as IndexError, ParseWork, Pdf as IndexedPdf, Refusal, content_work, parse_work,
};

const MAX_FILE_BYTES: usize = 128 * 1024 * 1024;
const MAX_PAGE_WORK: u64 = 256 * 1024 * 1024;
const MAX_PIXELS: usize = 16 * 1024 * 1024;

/// An opened PDF. The indexed source is reused across page renders.
pub struct Document {
    indexed: Arc<IndexedPdf>,
    pdf: Pdf,
    parse: ParseWork,
    encrypted: bool,
    settings: InterpreterSettings,
    destination_pages: OnceLock<HashMap<ObjRef, usize>>,
}

impl Document {
    /// Open an unencrypted PDF with the default interpreter settings.
    pub fn open(bytes: Vec<u8>) -> Result<Self, Error> {
        Self::open_with_settings(bytes, InterpreterSettings::default())
    }

    /// Open an unencrypted PDF with application-provided font and CMap resolvers.
    pub fn open_with_settings(
        bytes: Vec<u8>,
        settings: InterpreterSettings,
    ) -> Result<Self, Error> {
        Self::open_inner(bytes, settings, None)
    }

    /// Authenticate a protected PDF and open it for viewing only.
    pub fn open_with_password(bytes: Vec<u8>, password: &str) -> Result<Self, Error> {
        Self::open_inner(bytes, InterpreterSettings::default(), Some(password))
    }

    fn open_inner(
        bytes: Vec<u8>,
        settings: InterpreterSettings,
        password: Option<&str>,
    ) -> Result<Self, Error> {
        let source = Arc::new(bytes);
        let (indexed, parse, encrypted) = match Self::index(&source) {
            Ok((indexed, parse)) => (indexed, parse, false),
            Err(Error::EncryptedPdf) => {
                let password = password.ok_or(Error::EncryptedPdf)?;
                let input = Arc::try_unwrap(source).map_err(|_| Error::InvalidPdf)?;
                let clear = Arc::new(security::decrypt(input, password)?);
                let (indexed, parse) = Self::index(&clear)?;
                (indexed, parse, true)
            }
            Err(error) => return Err(error),
        };
        let pdf = Pdf::from_imported(Arc::clone(&indexed)).map_err(|error| match error {
            LoadPdfError::Invalid => Error::InvalidPdf,
            LoadPdfError::Encrypted => Error::EncryptedPdf,
        })?;
        Ok(Self {
            indexed,
            pdf,
            parse,
            encrypted,
            settings,
            destination_pages: OnceLock::new(),
        })
    }

    // A previous revision can hold the encryption dictionary while the
    // current trailer supplies the root. Both probes can detect encryption.
    fn index(bytes: &Arc<Vec<u8>>) -> Result<(Arc<IndexedPdf>, ParseWork), Error> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(Error::Limit);
        }
        let parse = parse_work(bytes, MAX_PAGE_WORK).map_err(|error| match error {
            Refusal::Encrypted => Error::EncryptedPdf,
            _ => Error::Limit,
        })?;
        let indexed = IndexedPdf::new(Arc::clone(bytes)).map_err(|error| match error {
            IndexError::Invalid => Error::InvalidPdf,
            IndexError::Encrypted => Error::EncryptedPdf,
        })?;
        Ok((Arc::new(indexed), parse))
    }

    /// Whether this document was opened from an encrypted source.
    pub fn is_encrypted(&self) -> bool {
        self.encrypted
    }

    /// Number of pages in document order.
    pub fn page_count(&self) -> usize {
        self.pdf.page_count()
    }

    /// Dimensions of a zero-based page in PDF points, with rotation applied.
    pub fn page_size(&self, index: usize) -> Option<(f64, f64)> {
        let (width, height) = self.indexed.pages().get(index)?.render_dimensions();
        Some((f64::from(width), f64::from(height)))
    }

    /// Render a zero-based page to RGBA8 at `scale` pixels per PDF point.
    ///
    /// An optional flag cancels raster work as soon as the renderer observes
    /// it. Each call owns its frame and leaves the document ready to retry.
    pub fn render_page(
        &self,
        index: usize,
        scale: f64,
        cancel: Option<&AtomicBool>,
    ) -> Result<Frame, Error> {
        check_render(scale, cancel)?;
        let size = self.page_size(index).ok_or(Error::PageNotFound)?;
        let (width, height, pixels) = raster_size(size, scale)?;
        content_work(&self.indexed, index, MAX_PAGE_WORK, &self.parse, true)
            .map_err(|_| Error::Limit)?;
        let page = self.pdf.page(index).ok_or(Error::InvalidPdf)?;
        let mut canvas = canvas::Canvas::new(width, height, pixels, cancel);
        let mut context = Context::new(
            Affine::scale(scale) * page.initial_transform(true).to_kurbo(),
            Rect::new(0.0, 0.0, width as f64, height as f64),
            &InterpreterCache::new(),
            page.xref(),
            self.settings.clone(),
        );
        interpret_page(&page, &mut context, &mut canvas);
        Ok(Frame {
            width: width as u32,
            height: height as u32,
            rgba: canvas.finish()?,
        })
    }
}

fn check_render(scale: f64, cancel: Option<&AtomicBool>) -> Result<(), Error> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        return Err(Error::Cancelled);
    }
    if !scale.is_finite() || scale <= 0.0 {
        return Err(Error::InvalidScale);
    }
    Ok(())
}

fn raster_size(size: (f64, f64), scale: f64) -> Result<(usize, usize, usize), Error> {
    let width = pixel_length(size.0, scale)?;
    let height = pixel_length(size.1, scale)?;
    let pixels = width
        .checked_mul(height)
        .filter(|&pixels| pixels <= MAX_PIXELS)
        .ok_or(Error::Limit)?;
    Ok((width, height, pixels))
}

fn pixel_length(points: f64, scale: f64) -> Result<usize, Error> {
    let length = (points * scale).ceil();
    if length <= 0.0 || length.is_nan() {
        return Err(Error::InvalidPdf);
    }
    if length > MAX_PIXELS as f64 {
        return Err(Error::Limit);
    }
    Ok(length as usize)
}

/// A rendered page in straight-alpha RGBA8, with the top-left pixel first.
pub struct Frame {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Frame {
    /// Frame width in pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Frame height in pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The packed RGBA8 scanlines.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}

/// Why a document could not be opened or a page could not be rendered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The document or its page geometry is invalid.
    InvalidPdf,
    /// The RentnerPDF layout or its input resources are invalid.
    InvalidLayout,
    /// The document requires decryption.
    EncryptedPdf,
    /// The requested page is absent.
    PageNotFound,
    /// The requested raster scale is not positive and finite.
    InvalidScale,
    /// Parsing, rendering or memory exceeded its budget.
    Limit,
    /// Rendering was cancelled.
    Cancelled,
    /// The renderer does not handle this paint or compositing operation.
    UnsupportedContent,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidPdf => "invalid PDF",
            Self::InvalidLayout => "invalid RentnerPDF layout",
            Self::EncryptedPdf => "encrypted PDF",
            Self::PageNotFound => "page not found",
            Self::InvalidScale => "the render scale must be positive and finite",
            Self::Limit => "PDF viewer work or memory limit exceeded",
            Self::Cancelled => "page rendering cancelled",
            Self::UnsupportedContent => "unsupported page content, paint or compositing operation",
        })
    }
}

impl std::error::Error for Error {}
