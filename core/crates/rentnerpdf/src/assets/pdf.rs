//! PDF assets: existing documents whose pages serve as letterheads
//! (stationery) behind page content, embedded as form XObjects through
//! krilla's `pdf` feature (hayro-write). Only the page's own content and
//! resources are copied; its annotations and the source's structure,
//! outline and metadata are not.
//!
//! hayro-syntax parses without limits, so the work a file can cost is
//! measured first ([`model`]) and counted against
//! `Limits::max_letterhead_parse_bytes`, together with the content of every
//! page a render embeds ([`content`]).

mod content;
mod decode;
mod lexer;
mod meter;
mod model;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use krilla::pdf::{Pdf, PdfDocument};

use crate::error::{Error, ErrorCode};
use crate::limits::Limits;

/// A parsed PDF whose pages can be drawn.
pub(crate) struct PdfAsset {
    pub(crate) document: PdfDocument,
    /// Width and height in points of every page, rotation and crop box
    /// applied.
    pub(crate) pages: Vec<(f32, f32)>,
    /// Approximate memory the parsed PDF holds, for the cache budget.
    pub(crate) cost: usize,
    /// The work parsing the file can cost (D-14), counted for every render
    /// that uses it, cached or not.
    pub(crate) parse_work: u64,
    pdf: Arc<Pdf>,
    /// The work of embedding a page, by page index, measured on first use
    /// against the engine's budget.
    content: Mutex<HashMap<usize, Result<u64, decode::Refusal>>>,
}

impl PdfAsset {
    /// The work of embedding page `index`: decoding its content and
    /// compressing it again.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::LimitExceeded`] beyond `limits.max_letterhead_parse_bytes`
    /// or for stream parameters that would abort the parser.
    pub(crate) fn content_work(&self, index: usize, limits: &Limits) -> Result<u64, Error> {
        let budget = limits.max_letterhead_parse_bytes;
        let mut measured = self.content.lock().unwrap_or_else(PoisonError::into_inner);
        let work = *measured
            .entry(index)
            .or_insert_with(|| content::content_work(&self.pdf, index, budget));
        work.map_err(|refusal| refused(refusal, budget))
    }
}

/// Parses a PDF file after measuring what parsing it can cost.
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`] for files that are not PDFs, cannot be
/// parsed, are encrypted or have no pages; [`ErrorCode::LimitExceeded`]
/// beyond `limits.max_letterhead_parse_bytes` or for stream parameters that
/// would abort the parser.
pub(crate) fn read(source: Arc<Vec<u8>>, limits: &Limits) -> Result<PdfAsset, Error> {
    let unsupported = |message: String| Error::new(ErrorCode::UnsupportedImage, message);
    if !source.starts_with(b"%PDF-") {
        return Err(unsupported(
            "the letterhead asset is not a PDF file".to_owned(),
        ));
    }
    let budget = limits.max_letterhead_parse_bytes;
    let parse_work =
        model::parse_work(&source, budget).map_err(|refusal| refused(refusal, budget))?;
    if std::env::var_os("ZZ_WORK").is_some() {
        eprintln!("ZZWORK size={} work={}", source.len(), parse_work);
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
    let pdf = Arc::new(pdf);
    Ok(PdfAsset {
        document: PdfDocument::new(Arc::clone(&pdf)),
        pages,
        cost,
        parse_work,
        pdf,
        content: Mutex::new(HashMap::new()),
    })
}

fn refused(refusal: decode::Refusal, budget: u64) -> Error {
    Error::new(
        ErrorCode::LimitExceeded,
        match refusal {
            decode::Refusal::Budget => format!(
                "reading the letterhead PDF takes more than {budget} bytes of parsing work, the limit (maxLetterheadParseBytes)"
            ),
            decode::Refusal::Predictor => format!(
                "a stream of the letterhead PDF has predictor parameters with rows beyond {} bytes",
                decode::MAX_PREDICTOR_ROW
            ),
        },
    )
}
