//! How often a render's progress reaches JavaScript: the render threads
//! report every page, the event loop gets at most one update per interval.

use std::time::{Duration, Instant};

use crate::{RenderProgress, RenderStage};

/// The shortest time between two updates of one render, and the time a
/// render runs before its first update: renders that finish sooner report
/// only [`RenderStage::Done`].
pub(super) const INTERVAL: Duration = Duration::from_millis(100);

/// Decides which reports of one render reach JavaScript.
#[derive(Default)]
pub(super) struct Throttle {
    started: Option<Instant>,
    spacing: Spacing,
}

impl Throttle {
    /// After the first interval: a new stage at once, and otherwise one
    /// report per interval. [`RenderStage::Done`] always.
    pub(super) fn admit(&mut self, progress: &RenderProgress, now: Instant) -> bool {
        if progress.stage == RenderStage::Done {
            return true;
        }
        let started = *self.started.get_or_insert(now);
        if now.saturating_duration_since(started) < INTERVAL {
            return false;
        }
        self.spacing.admit(progress, now)
    }
}

/// Keeps one interval between two updates of the same stage. The event
/// loop may deliver two reports the [`Throttle`] admitted back to back, so
/// the delivery spaces them again.
#[derive(Default)]
pub(super) struct Spacing {
    last: Option<(Instant, RenderStage)>,
}

impl Spacing {
    /// A new stage and [`RenderStage::Done`] at once, otherwise one update
    /// per interval.
    pub(super) fn admit(&mut self, progress: &RenderProgress, now: Instant) -> bool {
        if progress.stage != RenderStage::Done
            && let Some((at, stage)) = self.last
            && stage == progress.stage
            && now.saturating_duration_since(at) < INTERVAL
        {
            return false;
        }
        self.last = Some((now, progress.stage));
        true
    }
}

#[cfg(test)]
mod tests {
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
}
