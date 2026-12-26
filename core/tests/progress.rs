//! Render progress: a sink sees the stages in order, every written page and
//! a final report, and changes nothing in the output.

mod common;

use std::sync::{Arc, Mutex};

use common::{engine, long_document};
use rentnerpdf::{CancelToken, ErrorCode, ProgressSink, RenderInput, RenderProgress, RenderStage};

/// A sink that keeps every report.
fn recorder() -> (ProgressSink, Arc<Mutex<Vec<RenderProgress>>>) {
    let reports = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&reports);
    let sink = ProgressSink::new(move |progress| {
        kept.lock().expect("reports").push(*progress);
    });
    (sink, reports)
}

fn snapshot(recorded: &Arc<Mutex<Vec<RenderProgress>>>) -> Vec<RenderProgress> {
    recorded.lock().expect("reports").clone()
}

/// Reports never go back: neither to an earlier stage, nor to a smaller
/// fraction, nor to fewer pages within a stage.
#[track_caller]
fn assert_in_order(reports: &[RenderProgress]) {
    for pair in reports.windows(2) {
        let (before, after) = (&pair[0], &pair[1]);
        assert!(after.stage >= before.stage, "{before:?} then {after:?}");
        assert!(
            after.fraction >= before.fraction,
            "{before:?} then {after:?}"
        );
        if after.stage == before.stage {
            assert!(after.page >= before.page, "{before:?} then {after:?}");
            assert_ne!(after, before, "a repeated report");
        }
    }
    for report in reports {
        assert!((0.0..=1.0).contains(&report.fraction), "{report:?}");
    }
}

#[track_caller]
fn assert_done(report: Option<&RenderProgress>, pages: usize) {
    let report = report.expect("a final report");
    assert_eq!(report.stage, RenderStage::Done);
    assert_eq!(report.page, Some(pages));
    assert_eq!(report.pages, Some(pages));
    assert!((report.fraction - 1.0).abs() < f64::EPSILON);
}

#[test]
fn a_render_reports_its_stages_and_pages_without_changing_the_pdf() {
    let engine = engine();
    let json = long_document(2_000);
    let plain = engine.render_detailed(&json).expect("renders");
    let pages = plain.page_count;
    assert!(pages > 20, "{pages} pages");

    let (sink, recorded) = recorder();
    let input = RenderInput::new(json.as_bytes()).with_progress(sink.clone());
    assert_eq!(input.progress_sink(), Some(&sink));
    let reported = engine.render_detailed(input).expect("renders");
    assert!(reported.pdf == plain.pdf, "the sink changed the PDF");

    let reports = snapshot(&recorded);
    assert_in_order(&reports);
    let first = reports.first().expect("reports");
    assert_eq!(first.stage, RenderStage::Read);
    assert_eq!((first.page, first.pages, first.fraction), (None, None, 0.0));
    assert_done(reports.last(), pages);
    // Shaping reports its share before the pages break, then pagination
    // counts the pages it laid out.
    let layout = reports
        .iter()
        .filter(|report| report.stage == RenderStage::Layout)
        .collect::<Vec<_>>();
    assert!(
        layout
            .iter()
            .any(|report| report.page.is_none() && report.fraction > 0.1),
        "{layout:?}"
    );
    assert!(
        layout.iter().any(|report| report.page == Some(pages)),
        "{layout:?}"
    );
    // Every written page, with the page count.
    let written = reports
        .iter()
        .filter(|report| report.stage == RenderStage::Write)
        .map(|report| (report.page, report.pages))
        .collect::<Vec<_>>();
    let expected = (0..=pages)
        .map(|page| (Some(page), Some(pages)))
        .collect::<Vec<_>>();
    assert_eq!(written, expected);
    assert!(
        reports
            .iter()
            .any(|report| report.stage == RenderStage::Finish)
    );
}

#[test]
fn renders_without_a_sink_and_on_other_threads_stay_the_same() {
    let engine = Arc::new(engine());
    let json = long_document(300);
    let plain = engine.render(&json).expect("renders");
    let (sink, recorded) = recorder();
    let (sender, receiver) = std::sync::mpsc::channel();
    let input =
        RenderInput::owned(json.into_bytes(), rentnerpdf::InputFormat::Json).with_progress(sink);
    engine.spawn(move |engine| {
        let _ = sender.send(engine.render(input));
    });
    let spawned = receiver.recv().expect("a result").expect("renders");
    assert!(spawned == plain, "the sink changed the PDF");
    let reports = snapshot(&recorded);
    assert_in_order(&reports);
    assert_eq!(
        reports.last().map(|report| report.stage),
        Some(RenderStage::Done)
    );
}

#[test]
fn failed_and_cancelled_renders_stop_reporting() {
    let engine = engine();
    let (sink, recorded) = recorder();
    let error = engine
        .render(
            RenderInput::new(br#"{"v":1,"pages":[{"children":[{"t":"nope"}]}]}"#)
                .with_progress(sink),
        )
        .expect_err("an invalid document");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    let stages = snapshot(&recorded)
        .iter()
        .map(|report| report.stage)
        .collect::<Vec<_>>();
    assert_eq!(stages, [RenderStage::Read]);

    // Nothing follows the report whose sink cancelled the render: not while
    // the pages are written, not from the threads that shape the text and
    // not after the last page, before the PDF is finished.
    let json = long_document(2_000);
    let reports = cancelled_at(json.as_bytes(), |report| {
        report.stage == RenderStage::Write && report.page == Some(2)
    });
    assert_eq!(
        reports.last().map(|report| (report.stage, report.page)),
        Some((RenderStage::Write, Some(2)))
    );
    let shaping = |report: &RenderProgress| {
        report.stage == RenderStage::Layout && report.page.is_none() && report.fraction > 0.03
    };
    let reports = cancelled_at(json.as_bytes(), shaping);
    assert_eq!(reports.iter().filter(|report| shaping(report)).count(), 1);
    assert!(shaping(reports.last().expect("reports")));
    let reports = cancelled_at(br#"{"v":1,"pages":[{}]}"#, |report| {
        report.stage == RenderStage::Write && report.page == Some(1)
    });
    assert_eq!(
        reports.last().map(|report| report.stage),
        Some(RenderStage::Write)
    );
}

/// Renders `document` with a sink that cancels the render at the first
/// report `cancels` accepts; returns the reports of the aborted render.
fn cancelled_at(
    document: &[u8],
    cancels: impl Fn(&RenderProgress) -> bool + Send + Sync + 'static,
) -> Vec<RenderProgress> {
    let token = CancelToken::new();
    let cancel = token.clone();
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&recorded);
    let sink = ProgressSink::new(move |progress| {
        kept.lock().expect("reports").push(*progress);
        if cancels(progress) {
            cancel.cancel();
        }
    });
    let error = engine()
        .render(
            RenderInput::new(document)
                .with_cancel(token)
                .with_progress(sink),
        )
        .expect_err("cancelled");
    assert_eq!(error.code(), ErrorCode::Aborted);
    let reports = snapshot(&recorded);
    assert_in_order(&reports);
    reports
}

#[cfg(feature = "live-preview")]
#[test]
fn previews_report_like_renders() {
    let engine = engine();
    let json = long_document(600);
    let pages = engine.render_detailed(&json).expect("renders").page_count;

    // A draw list lays the pages out but writes no PDF.
    let (sink, recorded) = recorder();
    let list = engine
        .render_preview(RenderInput::new(json.as_bytes()).with_progress(sink), "")
        .expect("a draw list");
    assert!(list.starts_with(b"RPDL"));
    let reports = snapshot(&recorded);
    assert_in_order(&reports);
    assert!(
        reports
            .iter()
            .all(|report| report.stage != RenderStage::Write)
    );
    assert_done(reports.last(), pages);

    // Version 1 with the PDF flag: the preview renders the PDF.
    let (sink, recorded) = recorder();
    let pdf = engine
        .render_preview(
            RenderInput::new(json.as_bytes()).with_progress(sink),
            "AgAB",
        )
        .expect("a PDF");
    let plain = engine
        .render_preview(RenderInput::new(json.as_bytes()), "AgAB")
        .expect("a PDF");
    assert!(pdf == plain, "the sink changed the PDF");
    let reports = snapshot(&recorded);
    assert_in_order(&reports);
    assert!(
        reports
            .iter()
            .any(|report| report.stage == RenderStage::Write)
    );
    assert_done(reports.last(), pages);
}
