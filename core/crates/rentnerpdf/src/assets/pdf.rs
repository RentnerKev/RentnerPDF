//! PDF assets: existing documents whose pages serve as letterheads
//! (stationery) behind page content, embedded as form XObjects through
//! krilla's `pdf` feature (hayro-write). Only the page's own content and
//! resources are copied; its annotations and the source's structure,
//! outline and metadata are not.

use std::sync::Arc;

use krilla::pdf::{Pdf, PdfDocument};

use crate::error::{Error, ErrorCode};

/// A parsed PDF whose pages can be drawn.
pub(crate) struct PdfAsset {
    pub(crate) document: PdfDocument,
    /// Width and height in points of every page, rotation and crop box
    /// applied.
    pub(crate) pages: Vec<(f32, f32)>,
    /// Approximate memory the parsed PDF holds, for the cache budget.
    pub(crate) cost: usize,
}

/// Parses a PDF file.
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`] for files that are not PDFs, cannot be
/// parsed, are encrypted or have no pages.
pub(crate) fn read(source: Arc<Vec<u8>>) -> Result<PdfAsset, Error> {
    let unsupported = |message: String| Error::new(ErrorCode::UnsupportedImage, message);
    if !source.starts_with(b"%PDF-") {
        return Err(unsupported(
            "the letterhead asset is not a PDF file".to_owned(),
        ));
    }
    let cost = source.len();
    let pdf = Pdf::new(source)
        .map_err(|error| unsupported(format!("the letterhead PDF cannot be read: {error:?}")))?;
    let pages: Vec<(f32, f32)> = pdf
        .pages()
        .iter()
        .map(|page| page.render_dimensions())
        .collect();
    if pages.is_empty() {
        return Err(unsupported("the letterhead PDF has no pages".to_owned()));
    }
    Ok(PdfAsset {
        document: PdfDocument::new(Arc::new(pdf)),
        pages,
        cost,
    })
}
