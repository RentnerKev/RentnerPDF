//! Bounded page rendering for PDFs and RentnerPDF layouts.

mod canvas;
mod content;
#[cfg(rentnerpdf_viewer_images)]
#[allow(unsafe_code, reason = "The image ABI exports unmangled symbols.")]
mod image_module;
mod layout;
mod raster;
mod security;
#[cfg(rentnerpdf_viewer_security)]
#[allow(unsafe_code, reason = "The security ABI exports unmangled symbols.")]
mod security_module;
mod standard_fonts;
#[cfg(all(
    target_arch = "wasm32",
    target_os = "unknown",
    not(rentnerpdf_wasm),
    not(rentnerpdf_viewer_images)
))]
mod status;
#[cfg(all(
    target_arch = "wasm32",
    target_os = "unknown",
    not(rentnerpdf_wasm),
    not(rentnerpdf_viewer_images),
    not(rentnerpdf_viewer_security)
))]
#[allow(unsafe_code, reason = "The viewer ABI exports unmangled symbols.")]
mod wasm;

#[cfg(rentnerpdf_host_images)]
pub(crate) use wasm::decode_image;

pub use content::{
    FieldOption, FieldRegion, FieldType, InvoiceFile, LinkDestination, LinkRegion, PageContent,
    TextRegion,
};
pub use layout::{LayoutDocument, LayoutFonts};
pub use standard_fonts::STANDARD_FONT_FILES;

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::geometry::{Affine, Rect};
use crate::hash::FxHashMap;
use crate::interpreter::syntax::{LoadPdfError, Pdf};
use crate::interpreter::{
    Cache, Context, InterpreterCache, InterpreterSettings, SharedProgramCache, TransformExt,
    interpret_page,
};
use crate::ir::InitialView;
use crate::pdf::syntax::object::{Array, Dict, ObjRef, Object};
use crate::pdf::syntax::{
    LoadPdfError as IndexError, ParseWork, Pdf as IndexedPdf, Refusal, content_work,
    has_encryption_trailer, has_missing, parse_work,
};
use crate::viewer::standard_fonts::StandardFonts;

const MAX_FILE_BYTES: usize = 128 * 1024 * 1024;
const MAX_PAGE_WORK: u64 = 256 * 1024 * 1024;
const MAX_PIXELS: usize = 16 * 1024 * 1024;
const WORK_UNMEASURED: u64 = u64::MAX;

/// An opened PDF. The indexed source is reused across page renders.
pub struct Document {
    indexed: Arc<IndexedPdf>,
    pdf: Pdf,
    parse: ParseWork,
    encrypted: bool,
    settings: InterpreterSettings,
    object_cache: Cache,
    font_programs: SharedProgramCache,
    standard_fonts: Arc<StandardFonts>,
    /// Shared by the pages, which mostly repeat the same glyphs.
    glyph_masks: Mutex<canvas::GlyphMasks>,
    page_work: Box<[AtomicU64]>,
    has_acroform: OnceLock<bool>,
    destination_pages: OnceLock<FxHashMap<ObjRef, usize>>,
    initial_view: OnceLock<InitialView>,
}

impl Document {
    /// Open a PDF with the default interpreter settings.
    ///
    /// This includes an encrypted PDF that only has an owner password: its
    /// user password is empty, so that everybody can read it. A PDF with a
    /// user password fails with [`Error::EncryptedPdf`].
    pub fn open(bytes: Vec<u8>) -> Result<Self, Error> {
        Self::open_with_settings(bytes, InterpreterSettings::default())
    }

    /// [`open`](Self::open) with application-provided font and CMap resolvers.
    ///
    /// Standard fonts that the application's font resolver does not supply
    /// use the substitutes from [`Document::add_standard_font`].
    pub fn open_with_settings(
        bytes: Vec<u8>,
        settings: InterpreterSettings,
    ) -> Result<Self, Error> {
        Self::open_inner(bytes, settings, Some(""))
    }

    /// Open a PDF that is not encrypted. Any other fails with
    /// [`Error::EncryptedPdf`], also if it needs no password. The callers do
    /// not link the decryption.
    #[cfg(any(feature = "live-preview", target_arch = "wasm32"))]
    pub(crate) fn open_unencrypted(bytes: Vec<u8>) -> Result<Self, Error> {
        Self::open_inner(bytes, InterpreterSettings::default(), None)
    }

    /// Authenticate a protected PDF and open it for viewing only.
    pub fn open_with_password(bytes: Vec<u8>, password: &str) -> Result<Self, Error> {
        Self::open_inner(bytes, InterpreterSettings::default(), Some(password))
    }

    /// Open the file that the security module of the browser viewer decrypted.
    #[cfg(rentnerpdf_host_images)]
    fn open_decrypted(bytes: Vec<u8>) -> Result<Self, Error> {
        let (indexed, parse) = Self::index(&Arc::new(bytes))?;
        Self::from_index(indexed, parse, true, InterpreterSettings::default())
    }

    fn open_inner(
        bytes: Vec<u8>,
        settings: InterpreterSettings,
        password: Option<&str>,
    ) -> Result<Self, Error> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(Error::Limit);
        }
        let (indexed, parse, encrypted) = if has_encryption_trailer(&bytes) {
            let password = password.ok_or(Error::EncryptedPdf)?;
            let clear = Arc::new(security::decrypt(bytes, password)?);
            let (indexed, parse) = Self::index(&clear)?;
            (indexed, parse, true)
        } else {
            let source = Arc::new(bytes);
            match Self::index(&source) {
                Ok((indexed, parse)) => (indexed, parse, false),
                Err(Error::EncryptedPdf) => {
                    let password = password.ok_or(Error::EncryptedPdf)?;
                    let input = Arc::try_unwrap(source).map_err(|_| Error::InvalidPdf)?;
                    let clear = Arc::new(security::decrypt(input, password)?);
                    let (indexed, parse) = Self::index(&clear)?;
                    (indexed, parse, true)
                }
                Err(error) => return Err(error),
            }
        };
        Self::from_index(indexed, parse, encrypted, settings)
    }

    fn from_index(
        indexed: Arc<IndexedPdf>,
        parse: ParseWork,
        encrypted: bool,
        mut settings: InterpreterSettings,
    ) -> Result<Self, Error> {
        let standard_fonts = Arc::new(StandardFonts::default());
        let application = settings.font_resolver;
        let substitute = standard_fonts.resolver();
        settings.font_resolver =
            Arc::new(move |query| application(query).or_else(|| substitute(query)));
        let pdf = Pdf::from_imported(Arc::clone(&indexed)).map_err(|error| match error {
            LoadPdfError::Invalid => Error::InvalidPdf,
            LoadPdfError::Encrypted => Error::EncryptedPdf,
        })?;
        let page_work = (0..pdf.page_count())
            .map(|_| AtomicU64::new(WORK_UNMEASURED))
            .collect();
        Ok(Self {
            indexed,
            pdf,
            parse,
            encrypted,
            settings,
            object_cache: Cache::new(),
            font_programs: SharedProgramCache::default(),
            standard_fonts,
            glyph_masks: Mutex::default(),
            page_work,
            has_acroform: OnceLock::new(),
            destination_pages: OnceLock::new(),
            initial_view: OnceLock::new(),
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

    pub(super) fn check_page_work(&self, index: usize, cap: u64) -> Result<(), Error> {
        let Some(slot) = self.page_work.get(index) else {
            return Err(Error::PageNotFound);
        };
        let cached = slot.load(Ordering::Relaxed);
        if cached != WORK_UNMEASURED {
            return if cached <= cap {
                Ok(())
            } else {
                Err(Error::Limit)
            };
        }
        let used =
            content_work(&self.indexed, index, cap, &self.parse, true).map_err(|_| Error::Limit)?;
        if !has_missing() {
            slot.store(used, Ordering::Relaxed);
        }
        Ok(())
    }

    pub(super) fn has_acroform(&self) -> bool {
        *self.has_acroform.get_or_init(|| {
            let index = self.indexed.xref();
            let Some(catalog) = index.get::<Dict>(index.root()) else {
                return false;
            };
            let Some(form) = catalog.get::<Dict>(b"AcroForm") else {
                return false;
            };
            form.get_raw::<Object>(b"XFA").is_none() && form.get::<Array>(b"Fields").is_some()
        })
    }

    /// The standard fonts that pages used without embedding them and that no
    /// substitute has been supplied for yet. Bit `n` stands for slot `n` of
    /// [`STANDARD_FONT_FILES`]. Rendering, text extraction and form exports set
    /// the bits; text in these fonts is not drawn.
    pub fn missing_standard_fonts(&self) -> u32 {
        self.standard_fonts.missing()
    }

    /// Supply the substitute font program (SFNT, CFF or Type 1) for slot
    /// `slot` of [`STANDARD_FONT_FILES`]. Pages render with it from the next
    /// call on.
    ///
    /// # Errors
    ///
    /// [`Error::UnsupportedFont`] if the slot does not exist or the program
    /// cannot be read, [`Error::Limit`] if it exceeds 1 MiB.
    pub fn add_standard_font(&self, slot: usize, program: Vec<u8>) -> Result<(), Error> {
        self.standard_fonts.insert(slot, program)?;
        // The pages before cached the missing program.
        self.font_programs.forget_missing();
        self.swap_glyph_masks(canvas::GlyphMasks::default());
        Ok(())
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
        self.render(index, scale, [255; 4], cancel)
    }

    /// Render a zero-based page without the white page behind its content.
    ///
    /// The colors of the frame have straight (not premultiplied) alpha. Objects that the page
    /// blends with its background keep their own color where nothing lies below them.
    pub fn render_page_transparent(
        &self,
        index: usize,
        scale: f64,
        cancel: Option<&AtomicBool>,
    ) -> Result<Frame, Error> {
        self.render(index, scale, [0; 4], cancel)
    }

    fn swap_glyph_masks(&self, masks: canvas::GlyphMasks) -> canvas::GlyphMasks {
        let mut shared = self
            .glyph_masks
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut shared, masks)
    }

    fn render(
        &self,
        index: usize,
        scale: f64,
        background: [u8; 4],
        cancel: Option<&AtomicBool>,
    ) -> Result<Frame, Error> {
        check_render(scale, cancel)?;
        let size = self.page_size(index).ok_or(Error::PageNotFound)?;
        let (width, height, pixels) = raster_size(size, scale)?;
        self.check_page_work(index, MAX_PAGE_WORK)?;
        let page = self.pdf.page(index).ok_or(Error::InvalidPdf)?;
        let cache = InterpreterCache::with_shared(
            self.object_cache.clone(),
            self.font_programs.clone(),
            false,
        );
        // A second thread that draws at the same time starts without masks.
        let masks = self.swap_glyph_masks(canvas::GlyphMasks::default());
        let draw = |isolate_groups, masks| {
            let mut canvas =
                canvas::Canvas::new(width, height, pixels, background, isolate_groups, cancel)?;
            canvas.set_glyph_masks(masks);
            let mut context = Context::new(
                Affine::scale(scale) * page.initial_transform(true).to_kurbo(),
                Rect::new(0.0, 0.0, width as f64, height as f64),
                &cache,
                page.xref(),
                self.settings.clone(),
            );
            interpret_page(&page, &mut context, &mut canvas);
            Ok::<_, Error>(canvas)
        };
        let mut canvas = draw(false, masks)?;
        if canvas.needs_isolation() {
            let masks = canvas.take_glyph_masks();
            drop(canvas);
            canvas = draw(true, masks)?;
        }
        self.swap_glyph_masks(canvas.take_glyph_masks());
        Ok(Frame {
            width: width as u32,
            height: height as u32,
            rgba: canvas.finish()?,
        })
    }
}

/// Overwrite sensitive key or password material without allowing LLVM dead-store elimination.
pub(crate) fn wipe(bytes: &mut [u8]) {
    bytes.fill(0);
    std::hint::black_box(bytes);
}

pub(super) const UPPER_HEX: &[u8; 16] = b"0123456789ABCDEF";

/// Append a PDF name token (`/Name`) with `#XX` escapes for irregular bytes.
pub(super) fn write_pdf_name(out: &mut Vec<u8>, value: &[u8]) {
    let is_regular = |byte: u8| {
        matches!(byte, b'!'..=b'~')
            && !matches!(
                byte,
                b'#' | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
            )
    };
    out.push(b'/');
    if value.iter().all(|&byte| is_regular(byte)) {
        out.extend_from_slice(value);
        return;
    }
    for &byte in value {
        if is_regular(byte) {
            out.push(byte);
        } else {
            out.extend_from_slice(&[
                b'#',
                UPPER_HEX[usize::from(byte >> 4)],
                UPPER_HEX[usize::from(byte & 15)],
            ]);
        }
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
    /// No font is available for the text of a RentnerPDF layout.
    FontNotFound,
    /// A font of a RentnerPDF layout or a substitute for a standard font
    /// cannot be read.
    UnsupportedFont,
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
    /// A filled form uses a character without an available glyph.
    MissingFormGlyph,
    /// The form exporter needs the packaged appearance font.
    MissingFormFont,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidPdf => "invalid PDF",
            Self::InvalidLayout => "invalid RentnerPDF layout",
            Self::FontNotFound => "no font is available for the text of the layout",
            Self::UnsupportedFont => "a supplied font cannot be read",
            Self::EncryptedPdf => "encrypted PDF",
            Self::PageNotFound => "page not found",
            Self::InvalidScale => "the render scale must be positive and finite",
            Self::Limit => "PDF viewer work or memory limit exceeded",
            Self::Cancelled => "page rendering cancelled",
            Self::UnsupportedContent => "unsupported page content, paint or compositing operation",
            Self::MissingFormGlyph => "a PDF form character is unavailable in the document fonts and Noto Sans; pass a font that contains it",
            Self::MissingFormFont => "load the packaged Noto Sans font to export this PDF form",
        })
    }
}

impl std::error::Error for Error {}
