//! Shaping the texts of a document, on the caller or together with the
//! engine's helper threads.

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::inline::InlineContent;
use super::text::{PreparedParagraph, Shaped, TextLeaf, shape_parts};
use crate::error::{Error, ErrorCode};
use crate::parallel::Parallel;
use crate::progress::{Progress, SHAPING_REPORTS};
use crate::text::{OwnedTextContext, TextContext, Typesetter};

/// A text to shape with the style of its leaf.
pub(super) struct ShapeJob<'a> {
    pub(super) leaf: Option<&'a TextLeaf>,
    pub(super) text: &'a str,
    /// Inline paragraphs: the end offset of each part in `text`.
    pub(super) ends: Option<&'a [usize]>,
}

/// Shapes every job, in order; reports the shaped share about
/// [`SHAPING_REPORTS`] times.
pub(super) fn shape_all(
    jobs: &[ShapeJob<'_>],
    text: TextContext<'_>,
    parallel: Parallel<'_>,
) -> Vec<Result<Shaped, Error>> {
    parallel.map(
        jobs.len(),
        || {
            let mut typesetter = Typesetter::new(text);
            let reports = Reports::new(jobs.len());
            jobs.iter()
                .map(|job| {
                    let result = match job.leaf {
                        Some(leaf) => leaf.shape_parts(&mut typesetter, job.text, job.ends),
                        None => Err(not_a_text_box()),
                    };
                    reports.count(text.progress, &result);
                    result
                })
                .collect()
        },
        || {
            let owned = OwnedJobs::new(jobs, text);
            move |claims| {
                let text = owned.context.context();
                let mut typesetter = Typesetter::new(text);
                claims.each(|index| {
                    let result = owned.shape(&mut typesetter, index);
                    owned.reports.count(text.progress, &result);
                    result
                });
            }
        },
    )
}

/// The jobs for helper threads, which cannot borrow from the document or the
/// tree. One allocation holds all texts.
struct OwnedJobs {
    context: OwnedTextContext,
    reports: Reports,
    text: String,
    ends: Vec<usize>,
    jobs: Vec<OwnedJob>,
}

struct OwnedJob {
    style: Option<(Arc<PreparedParagraph>, Option<Arc<InlineContent>>)>,
    text: Range<usize>,
    ends: Option<Range<usize>>,
}

impl OwnedJobs {
    fn new(jobs: &[ShapeJob<'_>], context: TextContext<'_>) -> Self {
        let mut text = String::with_capacity(jobs.iter().map(|job| job.text.len()).sum());
        let mut ends = Vec::new();
        let jobs: Vec<_> = jobs
            .iter()
            .map(|job| {
                let (text_start, ends_start) = (text.len(), ends.len());
                text.push_str(job.text);
                OwnedJob {
                    style: job.leaf.map(TextLeaf::shared_style),
                    text: text_start..text.len(),
                    ends: job.ends.map(|job_ends| {
                        ends.extend_from_slice(job_ends);
                        ends_start..ends.len()
                    }),
                }
            })
            .collect();
        Self {
            context: context.owned(),
            reports: Reports::new(jobs.len()),
            text,
            ends,
            jobs,
        }
    }

    fn shape(&self, typesetter: &mut Typesetter<'_>, index: usize) -> Result<Shaped, Error> {
        let job = &self.jobs[index];
        let Some((paragraph, inline)) = &job.style else {
            return Err(not_a_text_box());
        };
        shape_parts(
            typesetter,
            paragraph,
            inline.as_deref(),
            &self.text[job.text.clone()],
            job.ends.clone().map(|ends| &self.ends[ends]),
        )
    }
}

/// Counts the shaped texts of all threads for the progress reports.
struct Reports {
    total: usize,
    step: usize,
    shaped: AtomicUsize,
}

impl Reports {
    fn new(total: usize) -> Self {
        Self {
            total,
            step: (total / SHAPING_REPORTS).max(1),
            shaped: AtomicUsize::new(0),
        }
    }

    fn count(&self, progress: &Progress, result: &Result<Shaped, Error>) {
        if progress.is_enabled() {
            let done = self.shaped.fetch_add(1, Ordering::Relaxed) + 1;
            // A paragraph that failed fails the render, which reports
            // nothing more.
            if result.is_ok() && (done.is_multiple_of(self.step) || done == self.total) {
                progress.shaped(done, self.total);
            }
        }
    }
}

fn not_a_text_box() -> Error {
    Error::new(ErrorCode::Internal, "a pending text is not a text box")
}
