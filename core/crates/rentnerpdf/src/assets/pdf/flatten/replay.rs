//! A bounded recording of the first page's solid paths and outlines. Only
//! owned drawing operations cross documents. The target's PDF surface
//! still creates all resources, applies its standard and records locations.

use std::mem::size_of_val;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

use rentnerpdf_interpret::color::{AlphaColor, Color};
use rentnerpdf_interpret::{BlendMode, ClipPath, Device, DrawMode, DrawProps, Paint};
use rentnerpdf_pdf::geometry::{Affine, BezPath};

const DISABLED: u8 = 0;
const AVAILABLE: u8 = 1;
const BUILDING: u8 = 2;

pub(crate) struct ReplayCache {
    capacity: usize,
    state: AtomicU8,
    // None inside the cell means the page was successfully drawn but
    // uses features or space outside the recording's supported subset.
    page: OnceLock<Option<Plan>>,
}

impl ReplayCache {
    pub(in crate::assets::pdf) fn new(cost: usize) -> Self {
        Self {
            capacity: cost.min(256 * 1024),
            state: AtomicU8::new(DISABLED),
            page: OnceLock::new(),
        }
    }

    pub(in crate::assets::pdf) fn capacity(&self) -> usize {
        self.capacity
    }

    pub(in crate::assets::pdf) fn enable(&self) {
        self.state.store(AVAILABLE, Ordering::Release);
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Plan> {
        (index == 0).then(|| self.page.get()?.as_ref()).flatten()
    }

    pub(crate) fn claim(&self, index: usize) -> Option<Claim<'_>> {
        if index != 0 || self.page.get().is_some() {
            return None;
        }
        self.state
            .compare_exchange(AVAILABLE, BUILDING, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        let claim = Claim(self);
        self.page.get().is_none().then_some(claim)
    }
}

/// A complete survey recording awaiting the caller's per-render checks.
pub(crate) struct Pending<'a>(pub(super) Claim<'a>, pub(super) Recorder);

impl Pending<'_> {
    pub(crate) fn publish(self) {
        self.0.finish(Some(self.1));
    }
}

/// One render can record. Other renders continue drawing independently.
pub(crate) struct Claim<'a>(&'a ReplayCache);

impl Claim<'_> {
    pub(crate) fn start(&self) -> Recorder {
        self.start_with_limit(self.0.capacity)
    }

    pub(super) fn start_with_limit(&self, bytes: usize) -> Recorder {
        Recorder {
            ops: Vec::new(),
            // Account for Vec's minimum capacity as well as growth below.
            left: self
                .0
                .capacity
                .min(bytes)
                .saturating_sub(4 * size_of::<Op>()),
        }
    }

    pub(crate) fn finish(self, recording: Option<Recorder>) {
        let _ = self
            .0
            .page
            .set(recording.map(|r| Plan(r.ops.into_boxed_slice())));
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.0.state.store(AVAILABLE, Ordering::Release);
    }
}

enum Op {
    Path {
        path: BezPath,
        transform: Affine,
        rgba: AlphaColor,
        blend: BlendMode,
        mode: DrawMode,
    },
    Clip(ClipPath),
    PopClip,
    Group(f32, BlendMode),
    PopGroup,
}

pub(crate) struct Plan(Box<[Op]>);

impl Plan {
    pub(crate) fn draw(&self, device: &mut impl Device<'static>) {
        for op in &self.0 {
            match op {
                Op::Path {
                    path,
                    transform,
                    rgba,
                    blend,
                    mode,
                } => {
                    let props = DrawProps {
                        transform: *transform,
                        paint: Paint::Color(Color::from_rgba(*rgba)),
                        soft_mask: None,
                        blend_mode: *blend,
                    };
                    device.draw_path(path, props, mode);
                }
                Op::Clip(clip) => device.push_clip_path(clip),
                Op::PopClip => device.pop_clip(),
                Op::Group(opacity, blend) => device.push_transparency_group(*opacity, None, *blend),
                Op::PopGroup => device.pop_transparency_group(),
            }
        }
    }
}

pub(crate) struct Recorder {
    ops: Vec<Op>,
    left: usize,
}

impl Recorder {
    // Charge before cloning any source data. Vec's geometric growth
    // needs at most twice the number of used operation slots.
    fn push(&mut self, data: usize, op: impl FnOnce() -> Op) -> Option<()> {
        self.left = self
            .left
            .checked_sub(data.checked_add(2 * size_of::<Op>() + 32)?)?;
        self.ops.push(op());
        Some(())
    }

    pub(crate) fn path(
        &mut self,
        path: &BezPath,
        props: &DrawProps<'_>,
        mode: &DrawMode,
    ) -> Option<()> {
        let Paint::Color(color) = &props.paint else {
            return None;
        };
        if props.soft_mask.is_some() {
            return None;
        }
        let stroke = match mode {
            DrawMode::FillAndStroke(_, s) | DrawMode::Stroke(s) => Some(s),
            _ => None,
        };
        // Short dash arrays fit inside StrokeProps.
        if stroke.is_some_and(|s| s.dash_array.len() > 4) {
            return None;
        }
        self.push(size_of_val(path.elements()), || Op::Path {
            path: path.clone(),
            transform: props.transform,
            rgba: color.to_rgba(),
            blend: props.blend_mode,
            mode: mode.clone(),
        })
    }

    pub(crate) fn clip(&mut self, clip: &ClipPath) -> Option<()> {
        self.push(size_of_val(clip.path.elements()), || Op::Clip(clip.clone()))
    }

    pub(crate) fn pop_clip(&mut self) -> Option<()> {
        self.push(0, || Op::PopClip)
    }

    pub(crate) fn group(&mut self, opacity: f32, blend: BlendMode) -> Option<()> {
        self.push(0, || Op::Group(opacity, blend))
    }

    pub(crate) fn pop_group(&mut self) -> Option<()> {
        self.push(0, || Op::PopGroup)
    }
}

#[cfg(test)]
mod tests {
    use super::ReplayCache;

    #[test]
    fn only_a_completed_recording_is_shared_by_the_admitted_page() -> Result<(), &'static str> {
        let cache = ReplayCache::new(1 << 16);
        assert!(cache.claim(0).is_none());
        cache.enable();
        assert!(cache.claim(1).is_none());
        let unfinished = cache.claim(0).ok_or("no recording permit")?;
        assert!(cache.claim(0).is_none());
        drop(unfinished);
        assert!(cache.get(0).is_none());
        let successful = cache
            .claim(0)
            .ok_or("abandoned recording prevented retry")?;
        let mut recording = successful.start();
        recording.pop_clip().ok_or("test exceeded the capacity")?;
        successful.finish(Some(recording));
        assert!(cache.get(0).is_some());
        assert!(cache.get(1).is_none());
        assert!(cache.claim(0).is_none());
        Ok(())
    }
}
