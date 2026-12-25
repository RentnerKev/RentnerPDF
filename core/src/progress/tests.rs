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
