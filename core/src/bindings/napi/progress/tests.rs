use std::time::{Duration, Instant};

use super::{INTERVAL, Spacing, Throttle};
use crate::{RenderProgress, RenderStage};

fn report(stage: RenderStage) -> RenderProgress {
    RenderProgress {
        stage,
        page: None,
        pages: None,
        fraction: 0.5,
    }
}

#[test]
fn a_render_shorter_than_the_interval_reports_only_its_end() {
    let start = Instant::now();
    let mut throttle = Throttle::default();
    assert!(!throttle.admit(&report(RenderStage::Read), start));
    let soon = start + INTERVAL / 2;
    assert!(!throttle.admit(&report(RenderStage::Write), soon));
    assert!(!throttle.admit(&report(RenderStage::Finish), soon));
    assert!(throttle.admit(&report(RenderStage::Done), soon));
}

#[test]
fn later_reports_pass_once_per_interval_or_with_a_new_stage() {
    let start = Instant::now();
    let at = |millis| start + Duration::from_millis(millis);
    let mut throttle = Throttle::default();
    assert!(!throttle.admit(&report(RenderStage::Read), at(0)));
    assert!(throttle.admit(&report(RenderStage::Layout), at(100)));
    assert!(!throttle.admit(&report(RenderStage::Layout), at(150)));
    assert!(throttle.admit(&report(RenderStage::Write), at(160)));
    assert!(!throttle.admit(&report(RenderStage::Write), at(259)));
    assert!(throttle.admit(&report(RenderStage::Write), at(260)));
    assert!(throttle.admit(&report(RenderStage::Finish), at(261)));
    assert!(throttle.admit(&report(RenderStage::Done), at(262)));
}

#[test]
fn updates_delivered_late_keep_the_interval() {
    let start = Instant::now();
    let at = |millis| start + Duration::from_millis(millis);
    let mut spacing = Spacing::default();
    // Admitted at 100 and 200 ms, delivered at 199 and 200 ms.
    assert!(spacing.admit(&report(RenderStage::Write), at(199)));
    assert!(!spacing.admit(&report(RenderStage::Write), at(200)));
    assert!(spacing.admit(&report(RenderStage::Write), at(299)));
    assert!(spacing.admit(&report(RenderStage::Finish), at(300)));
    assert!(spacing.admit(&report(RenderStage::Done), at(301)));
}
