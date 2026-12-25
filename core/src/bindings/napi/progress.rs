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
mod tests;
