//! Wrap decisions and raster placement details reported by
//! [`Engine::render_detailed`](crate::Engine::render_detailed).

use std::fmt;

/// Why content moved to another page or overflowed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum WrapReason {
    /// The box moved because the box after it could not start on the page
    /// (`break-after-avoid` / `keep-with-next`, `break-before-avoid`).
    KeepWithNext,
    /// A `break-inside-avoid` box moved to keep it on one page.
    KeepTogether,
    /// A `break-inside-avoid` box is taller than the space an empty page
    /// leaves for it and was split anyway.
    KeepTogetherTooTall,
    /// Lines moved (or a split broke the rules) because of `widows` and
    /// `orphans`.
    WidowsOrphans,
    /// The box did not fit in the rest of the page and moved, for example a
    /// table row at a table break.
    DoesNotFit,
    /// Content taller than an empty page was placed anyway and overflows it.
    ForcedOversize,
}

impl WrapReason {
    /// The reason as written in bindings and documentation, for example
    /// `KEEP_WITH_NEXT`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::KeepWithNext => "KEEP_WITH_NEXT",
            Self::KeepTogether => "KEEP_TOGETHER",
            Self::KeepTogetherTooTall => "KEEP_TOGETHER_TOO_TALL",
            Self::WidowsOrphans => "WIDOWS_ORPHANS",
            Self::DoesNotFit => "DOES_NOT_FIT",
            Self::ForcedOversize => "FORCED_OVERSIZE",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::KeepWithNext => {
                "moved to the next page to stay with the content after it (keep-with-next, break-after-avoid or break-before-avoid)"
            }
            Self::KeepTogether => "moved to the next page to stay on one page (break-inside-avoid)",
            Self::KeepTogetherTooTall => {
                "split although it should stay on one page (break-inside-avoid): it is taller than a page's content area"
            }
            Self::WidowsOrphans => {
                "lines moved to keep at least `orphans` lines before and `widows` lines after the page break"
            }
            Self::DoesNotFit => "moved to the next page: it does not fit in the rest of the page",
            Self::ForcedOversize => {
                "placed although it is taller than a page's content area; it overflows the page"
            }
        }
    }
}

impl fmt::Display for WrapReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One move or forced placement: the page, the node's IR path and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrapDiagnostic {
    page: usize,
    path: String,
    reason: WrapReason,
}

impl WrapDiagnostic {
    pub(crate) fn new(page: usize, path: String, reason: WrapReason) -> Self {
        Self { page, path, reason }
    }

    /// Index of the output page, from 0 (not the printed page number):
    /// where the content was forced, or the page it could not stay on.
    #[must_use]
    pub fn page_index(&self) -> usize {
        self.page
    }

    /// IR path of the node, for example `pages[0].children[3]`.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    #[must_use]
    pub fn reason(&self) -> WrapReason {
        self.reason
    }

    /// A sentence explaining the reason.
    #[must_use]
    pub fn message(&self) -> &'static str {
        self.reason.description()
    }
}

impl fmt::Display for WrapDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} on page {} at {}: {}",
            self.reason,
            self.page + 1,
            self.path,
            self.message()
        )
    }
}

/// How a raster image's PDF stream was produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ImageEmbedding {
    /// The original JPEG file is used unchanged as the DCT stream.
    JpegPassThrough,
    /// The original PNG IDAT bytes are used unchanged as a Flate stream.
    PngPassThrough,
    /// Decoded samples are encoded into new Flate streams.
    Decoded,
}

impl ImageEmbedding {
    /// The value used by both JavaScript bindings.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::JpegPassThrough => "jpeg-pass-through",
            Self::PngPassThrough => "png-pass-through",
            Self::Decoded => "decoded",
        }
    }
}

/// One raster placement, including the size of its image and soft-mask
/// payloads. Multiple placements can refer to the same embedded streams.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ImageDiagnostic {
    /// Zero-based index of the output page.
    pub page_index: usize,
    /// IR path of the image or of the SVG that contains it.
    pub path: String,
    /// Source width in pixels.
    pub width_px: u32,
    /// Source height in pixels.
    pub height_px: u32,
    effective_dpi: (f64, f64),
    /// Bytes in the encoded image and soft-mask streams.
    pub embedded_bytes: usize,
    /// The image's PDF encoding path.
    pub embedding: ImageEmbedding,
}

// Both DPI values are positive and finite by construction.
impl Eq for ImageDiagnostic {}

impl ImageDiagnostic {
    /// Effective horizontal and vertical DPI, measured before clipping.
    pub fn effective_dpi(&self) -> (f64, f64) {
        self.effective_dpi
    }

    pub(crate) fn from_image(
        page_index: usize,
        path: &str,
        image: &rentnerpdf_pdf::image::Image,
        placement: (f64, f64),
    ) -> Option<Self> {
        use rentnerpdf_pdf::image::ImageEmbedding as PdfEmbedding;

        let (width_px, height_px) = image.size();
        let dpi_x = f64::from(width_px) * 72.0 / placement.0;
        let dpi_y = f64::from(height_px) * 72.0 / placement.1;
        if !(dpi_x > 0.0 && dpi_x.is_finite() && dpi_y > 0.0 && dpi_y.is_finite()) {
            return None;
        }
        let (embedding, embedded_bytes) = image.embedding()?;
        Some(Self {
            page_index,
            path: path.to_owned(),
            width_px,
            height_px,
            effective_dpi: (dpi_x, dpi_y),
            embedded_bytes,
            embedding: match embedding {
                PdfEmbedding::Jpeg => ImageEmbedding::JpegPassThrough,
                PdfEmbedding::Png => ImageEmbedding::PngPassThrough,
                PdfEmbedding::Flate => ImageEmbedding::Decoded,
            },
        })
    }
}
