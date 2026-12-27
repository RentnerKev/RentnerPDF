//! Alignment at the first baselines (CSS Box Alignment §9). A text has that
//! of its first line, and the boxes around it pass one on. A box without one
//! uses its bottom edge.

use crate::layout::geometry::LayoutOutput;

impl LayoutOutput {
    /// Where the box meets others at their baselines, from its top edge.
    pub(super) fn baseline_or_edge(&self) -> f32 {
        self.baseline.unwrap_or(self.size.height)
    }
}

/// The baseline that boxes in a row share, and the room they need on both
/// sides of it.
#[derive(Clone, Copy, Default)]
pub(super) struct SharedBaseline(Option<[f32; 2]>);

impl SharedBaseline {
    /// Adds a box that is `size` tall with its margins and has its baseline
    /// at `position`.
    pub(super) fn add(&mut self, position: f32, size: f32) {
        let own = [position, size - position];
        self.0 = Some(self.0.map_or(own, |[before, after]| {
            [before.max(own[0]), after.max(own[1])]
        }));
    }

    /// Where the baseline is in the row.
    pub(super) fn position(self) -> f32 {
        self.0.map_or(0.0, |[before, _]| before)
    }

    /// How tall the row has to be.
    pub(super) fn extent(self) -> f32 {
        self.0.map_or(0.0, |[before, after]| before + after)
    }
}

/// The baseline of a flex or grid container: the one that boxes in the row at
/// its top share, or else that of the first box there. Like in browsers, the
/// reverse directions count from the other end.
#[derive(Clone, Copy, Default)]
pub(super) struct TopRow {
    shared: Option<f32>,
    first: Option<f32>,
}

impl TopRow {
    /// Adds the next box of the row by its `baseline` in the container.
    pub(super) fn add(&mut self, baseline: f32, is_shared: bool, is_reversed: bool) {
        if is_shared {
            self.shared = Some(baseline);
        }
        if is_reversed || self.first.is_none() {
            self.first = Some(baseline);
        }
    }

    pub(super) fn baseline(self) -> Option<f32> {
        self.shared.or(self.first)
    }
}
