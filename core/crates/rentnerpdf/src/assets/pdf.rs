//! PDF assets: existing documents whose pages serve as letterheads
//! (stationery) behind page content, embedded as form XObjects through
//! Krilla's page importer. Only the page's own content and
//! resources are copied; its annotations and the source's structure,
//! outline and metadata are not.
//!
//! The reader measures parsing, stream expansion and resource copying against
//! `Limits::max_letterhead_parse_bytes` before embedding a page.
//! Native documents with a standard redraw the page through `flatten` and
//! charge that work to the same budget.

#[cfg(feature = "letterhead-redraw")]
pub(crate) mod flatten;

use rentnerpdf_syntax::{self as syntax, ParseWork, Refusal};

use std::sync::{Arc, OnceLock};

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
    parse_work: ParseWork,
    pdf: Arc<Pdf>,
    #[cfg(feature = "letterhead-redraw")]
    typed: OnceLock<
        Result<hayro_interpret::hayro_syntax::Pdf, hayro_interpret::hayro_syntax::LoadPdfError>,
    >,
    /// Allocate the individual page slots only when a page is used.
    work: Box<[OnceLock<Box<PageWork>>]>,
    #[cfg(feature = "letterhead-redraw")]
    pub(crate) replay: flatten::ReplayCache,
}

#[derive(Default)]
struct PageWork {
    // Embedded pages copy their resource dictionary. Redrawn pages do not.
    content: [OnceLock<u64>; 2],
    #[cfg(feature = "letterhead-redraw")]
    redraw: OnceLock<flatten::Facts>,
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
        copy_resources: bool,
    ) -> Result<u64, Error> {
        let Some(page) = self.work.get(index) else {
            return Ok(0);
        };
        let slot = &page.get_or_init(Box::default).content[usize::from(copy_resources)];
        if let Some(&work) = slot.get() {
            check_work(work, remaining, limit)?;
            return Ok(work);
        }
        let work = syntax::content_work(
            &self.pdf,
            index,
            remaining,
            &self.parse_work,
            copy_resources,
        )
        .map_err(|refusal| refused(refusal, limit))?;
        // A refusal under the current render's remaining budget is not cacheable.
        let _ = slot.set(work);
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
    ) -> Result<(flatten::Facts, Option<flatten::Pending<'_>>), Error> {
        let Some(page) = self.work.get(index) else {
            return Ok((flatten::Facts::default(), None));
        };
        let slot = &page.get_or_init(Box::default).redraw;
        if let Some(&facts) = slot.get() {
            check_work(facts.work, remaining, limit)?;
            return Ok((facts, None));
        }
        let (facts, pending) = flatten::survey(self.source()?, index, remaining, &self.replay);
        check_work(facts.work, remaining, limit)?;
        let _ = slot.set(facts);
        Ok((facts, pending))
    }

    #[cfg(feature = "letterhead-redraw")]
    pub(crate) fn enable_replay(&self) {
        self.replay.enable();
    }

    /// The parsed file, for redrawing its pages.
    #[cfg(feature = "letterhead-redraw")]
    pub(crate) fn source(&self) -> Result<&hayro_interpret::hayro_syntax::Pdf, Error> {
        self.typed
            .get_or_init(|| hayro_interpret::hayro_syntax::Pdf::from_imported(self.pdf.clone()))
            .as_ref()
            .map_err(|error| {
                Error::new(
                    ErrorCode::UnsupportedImage,
                    format!("the letterhead PDF cannot be interpreted: {error:?}"),
                )
            })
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
        syntax::parse_work(&source, remaining).map_err(|refusal| refused(refusal, limit))?;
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
    let work: Box<[_]> = (0..pages.len()).map(|_| OnceLock::new()).collect();
    // Reserve cache space for every work slot even when it is initialized later.
    let cost = cost.saturating_add(
        work.len()
            .saturating_mul(size_of::<OnceLock<Box<PageWork>>>() + size_of::<PageWork>()),
    );
    #[cfg(feature = "letterhead-redraw")]
    let replay = flatten::ReplayCache::new(cost);
    #[cfg(feature = "letterhead-redraw")]
    let cost = cost.saturating_add(replay.capacity());
    let pdf = Arc::new(pdf);
    Ok(PdfAsset {
        document: PdfDocument::new(Arc::clone(&pdf)),
        pages,
        cost,
        parse_work,
        pdf,
        #[cfg(feature = "letterhead-redraw")]
        typed: OnceLock::new(),
        work,
        #[cfg(feature = "letterhead-redraw")]
        replay,
    })
}

pub(super) fn check_work(work: u64, remaining: u64, limit: u64) -> Result<(), Error> {
    if work > remaining {
        return Err(refused(Refusal::Budget, limit));
    }
    Ok(())
}

fn refused(refusal: Refusal, limit: u64) -> Error {
    let message = match refusal {
        Refusal::Encrypted => {
            return Error::new(
                ErrorCode::UnsupportedImage,
                "the letterhead PDF is encrypted",
            );
        }
        Refusal::DirectStream => {
            return Error::new(
                ErrorCode::UnsupportedImage,
                "the letterhead PDF contains a direct stream where an indirect object is required",
            );
        }
        Refusal::Budget => format!(
            "the letterhead PDFs exceed the render's limit of {limit} bytes of parsing work (maxLetterheadParseBytes)"
        ),
        Refusal::Predictor => format!(
            "a stream of the letterhead PDF has invalid predictor dimensions or rows beyond {} bytes",
            syntax::MAX_PREDICTOR_ROW
        ),
        Refusal::Structure(reason) => {
            format!("the letterhead PDF exceeds a structural limit: {reason}")
        }
    };
    Error::new(ErrorCode::LimitExceeded, message)
}

#[cfg(all(test, feature = "letterhead-redraw"))]
mod tests {
    use super::{Arc, ErrorCode, read};
    use crate::{Engine, EngineOptions, Limits, RenderInput};

    #[test]
    fn cold_survey_records_the_plain_letterhead_before_the_first_painter()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut options = EngineOptions {
            fonts: vec![
                include_bytes!("../../../../../web/src/fonts/NotoSans-Regular.ttf").to_vec(),
            ],
            ..EngineOptions::default()
        };
        let engine = Engine::new(options.clone())?;
        options.cache.max_image_bytes = 0;
        let uncached = Engine::new(options)?;
        let source = br#"{"v":1,"pages":[{"children":[{"t":"view","className":"h-4 bg-blue-500"},{"t":"text","text":"AC"}]}]}"#;
        let brief = engine.render(RenderInput::new(source))?;
        let asset = read(Arc::new(brief.clone()), u64::MAX, u64::MAX)?;
        asset.enable_replay();
        assert!(asset.redraw_facts(0, 0, 0).is_err());
        assert!(asset.replay.get(0).is_none());
        let (facts, pending) = asset.redraw_facts(0, u64::MAX, u64::MAX)?;
        assert!(facts.problem.is_none());
        assert_eq!(facts.pixels, 0);
        let recording = pending.ok_or("short letterhead should have a bounded recording")?;
        assert!(asset.replay.get(0).is_none());
        recording.publish();
        assert!(asset.replay.get(0).is_some());

        let doc = br#"{"v":1,"meta":{"title":"Letter","lang":"en","creationDate":"2026-12-01T08:30:00Z"},"standards":["pdf-a-3b"],"pages":[{"letterhead":{"asset":0}}]}"#;
        let input = || RenderInput::new(doc).with_assets(vec![brief.clone()]);
        let expected = uncached.render(input())?;
        assert!(engine.render(input())? == expected);
        assert!(engine.render(input())? == expected);
        Ok(())
    }

    #[test]
    fn cold_survey_leaves_feature_pages_to_the_existing_painter()
    -> Result<(), Box<dyn std::error::Error>> {
        let bytes = include_bytes!("../../../../../fixtures/pdf/letterhead-features.pdf");
        let asset = read(Arc::new(bytes.to_vec()), u64::MAX, u64::MAX)?;
        asset.enable_replay();
        let (facts, pending) = asset.redraw_facts(0, u64::MAX, u64::MAX)?;
        assert!(facts.pixels > 0);
        assert!(pending.is_none());
        assert!(asset.replay.claim(0).is_some());
        Ok(())
    }

    #[test]
    #[allow(clippy::expect_used, reason = "the fixture and options are valid")]
    fn redrawing_counts_against_the_letterhead_budget() {
        let letterhead =
            include_bytes!("../../../../../fixtures/pdf/letterhead-features.pdf").to_vec();
        let cap = 1 << 20;
        let asset = read(Arc::new(letterhead.clone()), cap, cap).expect("parsed letterhead");
        // Leave the redraw with no remaining work after parsing and reading the content.
        let without_redraw = asset.parse_work()
            + asset
                .content_work(0, cap, cap, false)
                .expect("letterhead content fits the budget");
        let engine = Engine::new(EngineOptions {
            fonts: vec![
                include_bytes!("../../../../../web/src/fonts/NotoSans-Regular.ttf").to_vec(),
            ],
            limits: Limits {
                max_letterhead_parse_bytes: without_redraw,
                ..Limits::default()
            },
            ..EngineOptions::default()
        })
        .expect("engine");
        let input = br#"{
            "v": 1,
            "meta": {"title":"Letter","lang":"en","creationDate":"2026-12-01T08:30:00Z"},
            "standards": ["pdf-a-3b"],
            "pages": [{"letterhead":{"asset":0},"children":[{"t":"text","text":"Dear customer"}]}]
        }"#;
        let error = engine
            .render(RenderInput::new(input).with_assets(vec![letterhead]))
            .expect_err("the redraw needs additional work");
        assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
        assert_eq!(error.path(), Some("pages[0].letterhead"));
    }
}
