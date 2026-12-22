//! Render progress: a render reports its stage and its pages to a
//! [`ProgressSink`] at the points where it checks its cancel token. Reports
//! never change the output.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use crate::cancel::CancelToken;

/// The stages of a render, in the order a render passes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum RenderStage {
    /// Reading the document and its images, SVGs, letterheads and
    /// attachments.
    Read,
    /// Styling, shaping text, breaking lines and pages.
    Layout,
    /// Drawing the pages into the PDF, one after another.
    Write,
    /// Embedding the fonts and images and serializing the file. This last
    /// step cannot be cancelled.
    Finish,
    /// The render has finished.
    Done,
}

impl RenderStage {
    /// The stage's name: `read`, `layout`, `write`, `finish` or `done`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Layout => "layout",
            Self::Write => "write",
            Self::Finish => "finish",
            Self::Done => "done",
        }
    }

    /// The stage's position, from 0 for [`RenderStage::Read`]; the bindings
    /// pass stages as these numbers.
    #[must_use]
    pub fn index(self) -> u32 {
        match self {
            Self::Read => 0,
            Self::Layout => 1,
            Self::Write => 2,
            Self::Finish => 3,
            Self::Done => 4,
        }
    }
}

/// Where a render is, as [`ProgressSink`] receives it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct RenderProgress {
    pub stage: RenderStage,
    /// Pages done in this stage: laid out while pages break
    /// ([`RenderStage::Layout`], `None` before), written
    /// ([`RenderStage::Write`]) or all of them ([`RenderStage::Finish`] and
    /// [`RenderStage::Done`]). `None` in [`RenderStage::Read`].
    pub page: Option<usize>,
    /// The page count, known once the layout is done: from
    /// [`RenderStage::Write`] on.
    pub pages: Option<usize>,
    /// An estimate of the share of the render that is done, from 0 to 1:
    /// every stage has a fixed share, and within a stage the shaped
    /// paragraphs and written pages count. It never decreases and is 1 in
    /// [`RenderStage::Done`].
    pub fraction: f64,
}

/// Receives the progress of the render it is passed to
/// ([`RenderInput::with_progress`](crate::RenderInput::with_progress)).
///
/// A render reports when it starts and finishes a stage, for every page it
/// lays out or writes, and while it shapes the text of a document, about
/// every 1/128 of its paragraphs. Those reports come from the threads
/// that shape text as well, but never at the same time: the sink receives
/// one report after another, in order, and the render waits while the
/// sink runs, so it should return quickly. A render that succeeds reports
/// [`RenderStage::Done`] last; a failed or cancelled render stops
/// reporting. Clones share the function.
///
/// ```
/// use std::sync::{Arc, Mutex};
///
/// use rentnerpdf::{Engine, EngineOptions, ProgressSink, RenderInput, RenderStage};
///
/// let engine = Engine::new(EngineOptions::default())?;
/// let stages = Arc::new(Mutex::new(Vec::new()));
/// let seen = Arc::clone(&stages);
/// let sink = ProgressSink::new(move |progress| {
///     seen.lock().unwrap().push(progress.stage);
/// });
/// let input = RenderInput::new(br#"{"v":1,"pages":[{}]}"#).with_progress(sink);
/// engine.render(input)?;
/// assert_eq!(stages.lock().unwrap().last(), Some(&RenderStage::Done));
/// # Ok::<(), rentnerpdf::Error>(())
/// ```
#[derive(Clone)]
pub struct ProgressSink(Arc<dyn Fn(&RenderProgress) + Send + Sync>);

impl ProgressSink {
    /// A sink that calls `report` for every report.
    #[must_use]
    pub fn new(report: impl Fn(&RenderProgress) + Send + Sync + 'static) -> Self {
        Self(Arc::new(report))
    }

    fn report(&self, progress: &RenderProgress) {
        (self.0)(progress);
    }
}

impl fmt::Debug for ProgressSink {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ProgressSink")
    }
}

/// Two sinks are equal when they share the function.
impl PartialEq for ProgressSink {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ProgressSink {}

// Where each stage starts within `fraction`. Measured on the 5,000-page text
// report of the benchmarks (S11) with every thread of a 12-thread laptop:
// reading 2 %, shaping 27 %, line breaking and sizing 14 %, pagination
// below 1 %, writing the pages 52 %, finishing 3 %. Other documents spend
// their time differently, so the fraction is an estimate.
const LAYOUT: f64 = 0.03;
/// Layout once every paragraph is shaped: line breaking and sizing follow.
const SHAPED: f64 = 0.3;
/// Layout once pages break; little time is left until the pages are
/// written.
const PAGINATE: f64 = 0.43;
const WRITE: f64 = 0.45;
const FINISH: f64 = 0.97;

/// Reports of shaped paragraphs per document, at most.
pub(crate) const SHAPING_REPORTS: usize = 128;

/// The reports of one render, in order: never back to an earlier stage, a
/// lower fraction or, within a stage, fewer pages. A preview that falls
/// back to a PDF lays out again; its second layout reports nothing new.
/// Clones report to the same sink, in the same order.
#[derive(Clone)]
pub(crate) struct Progress(Option<Arc<Reports>>);

struct Reports {
    sink: ProgressSink,
    /// The render's token: once it is cancelled, the stages that can still
    /// stop report nothing more.
    cancel: Option<CancelToken>,
    /// The last report, locked while the sink runs, so reports from several
    /// threads reach it one at a time.
    last: Mutex<Option<RenderProgress>>,
}

/// The progress of work that reports to nobody.
pub(crate) static NO_PROGRESS: Progress = Progress(None);

impl Progress {
    pub(crate) fn new(sink: Option<&ProgressSink>, cancel: Option<&CancelToken>) -> Self {
        Self(sink.map(|sink| {
            Arc::new(Reports {
                sink: sink.clone(),
                cancel: cancel.cloned(),
                last: Mutex::new(None),
            })
        }))
    }

    /// Whether anybody receives the reports; work that only exists to
    /// report can be skipped otherwise.
    pub(crate) fn is_enabled(&self) -> bool {
        self.0.is_some()
    }

    /// The start of [`RenderStage::Read`] or [`RenderStage::Layout`].
    pub(crate) fn stage(&self, stage: RenderStage) {
        let fraction = match stage {
            RenderStage::Read => 0.0,
            RenderStage::Layout => LAYOUT,
            RenderStage::Write => WRITE,
            RenderStage::Finish => FINISH,
            RenderStage::Done => 1.0,
        };
        self.report(stage, None, None, fraction);
    }

    /// `done` of the `total` paragraphs of the document are shaped.
    pub(crate) fn shaped(&self, done: usize, total: usize) {
        self.report(
            RenderStage::Layout,
            None,
            None,
            LAYOUT + (SHAPED - LAYOUT) * share(done, total),
        );
    }

    /// `pages` pages are laid out; a later layout pass counts again.
    pub(crate) fn paginated(&self, pages: usize) {
        self.report(RenderStage::Layout, Some(pages), None, PAGINATE);
    }

    /// `page` of `pages` pages are written.
    pub(crate) fn written(&self, page: usize, pages: usize) {
        self.report(
            RenderStage::Write,
            Some(page),
            Some(pages),
            WRITE + (FINISH - WRITE) * share(page, pages),
        );
    }

    /// Every page is written; the PDF is serialized next.
    pub(crate) fn finishing(&self, pages: usize) {
        self.report(RenderStage::Finish, Some(pages), Some(pages), FINISH);
    }

    /// The render of `pages` pages has finished.
    pub(crate) fn done(&self, pages: usize) {
        self.report(RenderStage::Done, Some(pages), Some(pages), 1.0);
    }

    fn report(&self, stage: RenderStage, page: Option<usize>, pages: Option<usize>, fraction: f64) {
        let Some(reports) = &self.0 else {
            return;
        };
        let mut last = reports.last.lock().unwrap_or_else(PoisonError::into_inner);
        // Checked under the lock: a sink that cancels stops the reports
        // other threads are waiting to make.
        if stage < RenderStage::Finish
            && reports
                .cancel
                .as_ref()
                .is_some_and(CancelToken::is_cancelled)
        {
            return;
        }
        let mut next = RenderProgress {
            stage,
            page,
            pages,
            fraction,
        };
        if let Some(last) = *last {
            if stage < last.stage {
                return;
            }
            next.fraction = fraction.max(last.fraction);
            if stage == last.stage {
                next.page = page.max(last.page);
                if next == last {
                    return;
                }
            }
        }
        *last = Some(next);
        reports.sink.report(&next);
    }
}

/// `done / total` within 0 and 1; 0 for nothing to do.
fn share(done: usize, total: usize) -> f64 {
    if total == 0 {
        return 0.0;
    }
    (done.min(total) as f64) / (total as f64)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, reason = "test code asserts invariants")]

    use std::sync::{Arc, Mutex};

    use super::{Progress, ProgressSink, RenderProgress, RenderStage};
    use crate::cancel::CancelToken;

    fn recorder() -> (ProgressSink, Arc<Mutex<Vec<RenderProgress>>>) {
        let reports = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&reports);
        let sink = ProgressSink::new(move |progress| {
            seen.lock().expect("reports").push(*progress);
        });
        (sink, reports)
    }

    #[test]
    fn reports_never_go_back() {
        let (sink, reports) = recorder();
        let progress = Progress::new(Some(&sink), None);
        progress.stage(RenderStage::Read);
        progress.stage(RenderStage::Layout);
        progress.shaped(64, 128);
        progress.shaped(32, 128);
        progress.paginated(3);
        // A second layout pass starts counting pages again.
        progress.paginated(1);
        progress.paginated(4);
        progress.written(0, 4);
        // A preview that falls back to a PDF reads and lays out again.
        progress.stage(RenderStage::Read);
        progress.shaped(128, 128);
        progress.written(1, 4);
        progress.written(1, 4);
        progress.finishing(4);
        progress.done(4);
        let reports = reports.lock().expect("reports");
        let summary: Vec<_> = reports
            .iter()
            .map(|report| (report.stage, report.page, report.pages))
            .collect();
        assert_eq!(
            summary,
            [
                (RenderStage::Read, None, None),
                (RenderStage::Layout, None, None),
                (RenderStage::Layout, None, None),
                (RenderStage::Layout, Some(3), None),
                (RenderStage::Layout, Some(4), None),
                (RenderStage::Write, Some(0), Some(4)),
                (RenderStage::Write, Some(1), Some(4)),
                (RenderStage::Finish, Some(4), Some(4)),
                (RenderStage::Done, Some(4), Some(4)),
            ]
        );
        assert!(
            reports
                .windows(2)
                .all(|pair| pair[0].fraction < pair[1].fraction || pair[0].page < pair[1].page)
        );
        assert_eq!(reports.first().map(|report| report.fraction), Some(0.0));
        assert_eq!(reports.last().map(|report| report.fraction), Some(1.0));
    }

    #[test]
    fn stages_have_names_and_numbers_in_order() {
        let stages = [
            RenderStage::Read,
            RenderStage::Layout,
            RenderStage::Write,
            RenderStage::Finish,
            RenderStage::Done,
        ];
        let names: Vec<_> = stages.iter().map(|stage| stage.as_str()).collect();
        assert_eq!(names, ["read", "layout", "write", "finish", "done"]);
        for (index, stage) in stages.iter().enumerate() {
            assert_eq!(stage.index() as usize, index);
        }
    }

    #[test]
    fn a_cancelled_render_reports_only_what_cannot_stop() {
        let (sink, reports) = recorder();
        let cancel = CancelToken::new();
        let progress = Progress::new(Some(&sink), Some(&cancel));
        progress.written(1, 4);
        cancel.cancel();
        progress.written(2, 4);
        progress.stage(RenderStage::Layout);
        // Past the last check, the PDF is finished whatever happens.
        progress.finishing(4);
        progress.done(4);
        let stages: Vec<_> = reports
            .lock()
            .expect("reports")
            .iter()
            .map(|report| (report.stage, report.page))
            .collect();
        assert_eq!(
            stages,
            [
                (RenderStage::Write, Some(1)),
                (RenderStage::Finish, Some(4)),
                (RenderStage::Done, Some(4)),
            ]
        );
    }

    #[test]
    fn work_without_a_sink_reports_nothing() {
        let progress = Progress::new(None, None);
        assert!(!progress.is_enabled());
        progress.done(1);
        let (sink, reports) = recorder();
        assert_ne!(sink, recorder().0);
        assert_eq!(sink, sink.clone());
        assert_eq!(format!("{sink:?}"), "ProgressSink");
        assert!(reports.lock().expect("reports").is_empty());
    }
}
