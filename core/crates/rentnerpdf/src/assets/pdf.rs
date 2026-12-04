//! PDF assets: existing documents whose pages serve as letterheads
//! (stationery) behind page content, embedded as form XObjects through
//! krilla's `pdf` feature (hayro-write). Only the page's own content and
//! resources are copied; its annotations and the source's structure,
//! outline and metadata are not.
//!
//! hayro-syntax parses without limits, so the work a file can cost is
//! measured first ([`model`]) and counted against
//! `Limits::max_letterhead_parse_bytes`, together with the content of every
//! page a render embeds ([`content`]). Documents with a standard draw the
//! page again instead of embedding it (`flatten`, with the
//! `letterhead-redraw` feature); what that writes is counted too.

mod content;
mod decode;
#[cfg(feature = "letterhead-redraw")]
pub(crate) mod flatten;
mod lexer;
mod meter;
mod model;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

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
    /// The work parsing the file can cost (D-14), counted for every render
    /// that uses it, cached or not.
    parse_work: model::ParseWork,
    pdf: Arc<Pdf>,
    /// The work of embedding a page, by page index, measured on first use
    /// against the engine's budget.
    content: Mutex<HashMap<usize, u64>>,
    /// What redrawing a page writes, by page index, measured on first use.
    #[cfg(feature = "letterhead-redraw")]
    redraws: Mutex<HashMap<usize, flatten::Facts>>,
}

impl PdfAsset {
    pub(crate) fn parse_work(&self) -> u64 {
        self.parse_work.bytes
    }

    /// The work of embedding page `index`: decoding its content and
    /// compressing it again.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::LimitExceeded`] beyond the remaining parse budget
    /// or for stream parameters that would abort the parser.
    pub(crate) fn content_work(
        &self,
        index: usize,
        remaining: u64,
        limit: u64,
    ) -> Result<u64, Error> {
        let cached = self
            .content
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&index)
            .copied();
        if let Some(work) = cached {
            check_work(work, remaining, limit)?;
            return Ok(work);
        }
        let work = content::content_work(&self.pdf, index, remaining, &self.parse_work)
            .map_err(|refusal| refused(refusal, limit))?;
        // A refusal under the current render's remaining budget is not cacheable.
        self.content
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(index, work);
        Ok(work)
    }

    /// What redrawing page `index` for a document with a standard writes
    /// ([`flatten::survey`]); its `work` counts toward the same budget as
    /// [`PdfAsset::content_work`].
    ///
    /// # Errors
    ///
    /// [`ErrorCode::LimitExceeded`] beyond the remaining parse budget.
    #[cfg(feature = "letterhead-redraw")]
    pub(crate) fn redraw_facts(
        &self,
        index: usize,
        remaining: u64,
        limit: u64,
    ) -> Result<flatten::Facts, Error> {
        let cached = self
            .redraws
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&index)
            .copied();
        let facts = match cached {
            Some(facts) => facts,
            None => {
                let facts = flatten::survey(&self.pdf, index, remaining);
                if facts.work > remaining {
                    // Counted only up to this render's remaining budget.
                    return Err(refused(decode::Refusal::Budget, limit));
                }
                self.redraws
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(index, facts);
                facts
            }
        };
        check_work(facts.work, remaining, limit)?;
        Ok(facts)
    }

    /// The parsed file, for redrawing its pages.
    #[cfg(feature = "letterhead-redraw")]
    pub(crate) fn source(&self) -> &Pdf {
        &self.pdf
    }
}

/// Parses a PDF file after measuring what parsing it can cost.
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`] for files that are not PDFs, cannot be
/// parsed, are encrypted or have no pages; [`ErrorCode::LimitExceeded`]
/// beyond the remaining parse budget or for stream parameters that
/// would abort the parser.
pub(crate) fn read(source: Arc<Vec<u8>>, remaining: u64, limit: u64) -> Result<PdfAsset, Error> {
    let unsupported = |message: String| Error::new(ErrorCode::UnsupportedImage, message);
    if !source.starts_with(b"%PDF-") {
        return Err(unsupported(
            "the letterhead asset is not a PDF file".to_owned(),
        ));
    }
    let parse_work =
        model::parse_work(&source, remaining).map_err(|refusal| refused(refusal, limit))?;
    // Include a conservative estimate for retained decoded streams and page data.
    let cost = usize::try_from(parse_work.bytes).unwrap_or(usize::MAX);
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
        #[cfg(feature = "letterhead-redraw")]
        redraws: Mutex::new(HashMap::new()),
    })
}

pub(super) fn check_work(work: u64, remaining: u64, limit: u64) -> Result<(), Error> {
    if work > remaining {
        return Err(refused(decode::Refusal::Budget, limit));
    }
    Ok(())
}

fn refused(refusal: decode::Refusal, limit: u64) -> Error {
    if refusal == decode::Refusal::Encrypted {
        return Error::new(
            ErrorCode::UnsupportedImage,
            "the letterhead PDF is encrypted",
        );
    }
    Error::new(
        ErrorCode::LimitExceeded,
        match refusal {
            decode::Refusal::Budget => format!(
                "the letterhead PDFs exceed the render's limit of {limit} bytes of parsing work (maxLetterheadParseBytes)"
            ),
            decode::Refusal::Predictor => format!(
                "a stream of the letterhead PDF has invalid predictor dimensions or rows beyond {} bytes",
                decode::MAX_PREDICTOR_ROW
            ),
            decode::Refusal::Structure(reason) => {
                format!("the letterhead PDF exceeds a structural limit: {reason}")
            }
            decode::Refusal::Encrypted => String::from("the letterhead PDF is encrypted"),
        },
    )
}
