//! The graphics state a content builder tracks.
//!
//! A content builder does not write `q`, `cm` and `gs` for every `push_*` call. It keeps the
//! pending transform and external graphics state here and emits them together when an
//! object is actually drawn.

use std::sync::Arc;

use crate::geometry::matrix::{Bounds, Matrix};
use crate::pdf::blend::BlendMode;
use crate::pdf::configure::ValidationError;
use crate::pdf::num::NormalizedF32;
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::writer::{Finish, Name, Ref};

#[derive(Debug, Hash, PartialEq, Eq, Default, Clone)]
struct Repr {
    non_stroking_alpha: Option<NormalizedF32>,
    stroking_alpha: Option<NormalizedF32>,
    blend_mode: Option<BlendMode>,
    mask: Option<Ref>,
}

/// The parts of an `ExtGState` dictionary: alphas, blend mode and soft mask.
#[derive(Debug, Clone, Hash, PartialEq, Eq, Default)]
pub(crate) struct ExtGState(Option<Arc<Repr>>);

impl ExtGState {
    pub(crate) fn new() -> Self {
        Self(None)
    }

    fn make_mut(&mut self) -> &mut Repr {
        Arc::make_mut(self.0.get_or_insert_with(|| Arc::new(Repr::default())))
    }

    #[must_use]
    pub(crate) fn stroking_alpha(mut self, alpha: NormalizedF32) -> Self {
        self.make_mut().stroking_alpha = Some(alpha);
        self
    }

    #[must_use]
    pub(crate) fn non_stroking_alpha(mut self, alpha: NormalizedF32) -> Self {
        self.make_mut().non_stroking_alpha = Some(alpha);
        self
    }

    #[must_use]
    pub(crate) fn blend_mode(mut self, blend_mode: BlendMode) -> Self {
        self.make_mut().blend_mode = Some(blend_mode);
        self
    }

    /// Sets the soft mask, an object of the `Masks` section.
    #[must_use]
    pub(crate) fn mask(mut self, mask: Ref) -> Self {
        self.make_mut().mask = Some(mask);
        self
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.as_ref().is_none_or(|repr| {
            repr.mask.is_none()
                && repr.stroking_alpha.is_none()
                && repr.non_stroking_alpha.is_none()
                && repr.blend_mode.is_none()
        })
    }

    /// Replaces the properties that `other` sets and keeps the others.
    pub(crate) fn combine(&mut self, other: &Self) {
        let Some(other) = &other.0 else {
            return;
        };
        if let Some(alpha) = other.stroking_alpha {
            self.make_mut().stroking_alpha = Some(alpha);
        }
        if let Some(alpha) = other.non_stroking_alpha {
            self.make_mut().non_stroking_alpha = Some(alpha);
        }
        if let Some(blend_mode) = other.blend_mode {
            self.make_mut().blend_mode = Some(blend_mode);
        }
        if let Some(mask) = other.mask {
            self.make_mut().mask = Some(mask);
        }
    }

    /// Registers the state as a resource of `kind` `ExtGState` and returns its object.
    pub(crate) fn register(self, ser: &mut Serializer) -> Ref {
        ser.register(self)
    }
}

impl Cacheable for ExtGState {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let Some(repr) = &self.0 else {
            ser.chunk(Section::ExtGStates).ext_graphics(root).finish();
            return;
        };
        let transparency = |ser: &mut Serializer| {
            let location = ser.location;
            ser.register_validation_error(ValidationError::Transparency(location));
        };
        if repr
            .non_stroking_alpha
            .is_some_and(|alpha| alpha != NormalizedF32::ONE)
            || repr
                .stroking_alpha
                .is_some_and(|alpha| alpha != NormalizedF32::ONE)
            || repr
                .blend_mode
                .is_some_and(|mode| mode != BlendMode::Normal)
            || repr.mask.is_some()
        {
            transparency(ser);
        }
        let mut state = ser.chunk(Section::ExtGStates).ext_graphics(root);
        if let Some(alpha) = repr.non_stroking_alpha {
            state.non_stroking_alpha(alpha.get());
        }
        if let Some(alpha) = repr.stroking_alpha {
            state.stroking_alpha(alpha.get());
        }
        if let Some(blend_mode) = repr.blend_mode {
            state.blend_mode(blend_mode.to_pdf());
        }
        if let Some(mask) = repr.mask {
            state.pair(Name(b"SMask"), mask);
        }
        state.finish();
    }
}

/// A simulation of the PDF graphics state, so that the transform and graphics state can be
/// written once per drawn object.
#[derive(Debug, PartialEq, Clone, Default)]
pub(crate) struct GraphicsState {
    ext_g_state: ExtGState,
    ctm: Matrix,
}

impl GraphicsState {
    pub(crate) fn transform(&self) -> Matrix {
        self.ctm
    }

    pub(crate) fn ext_g_state(&self) -> &ExtGState {
        &self.ext_g_state
    }
}

/// The stack of graphics states.
#[derive(Debug, PartialEq)]
pub(crate) struct GraphicsStates {
    // Never empty.
    states: Vec<GraphicsState>,
}

impl GraphicsStates {
    pub(crate) fn new() -> Self {
        Self {
            states: vec![GraphicsState::default()],
        }
    }

    pub(crate) fn cur(&self) -> &GraphicsState {
        match self.states.last() {
            Some(state) => state,
            None => unreachable_state(),
        }
    }

    fn cur_mut(&mut self) -> &mut GraphicsState {
        if self.states.is_empty() {
            self.states.push(GraphicsState::default());
        }
        let last = self.states.len() - 1;
        &mut self.states[last]
    }

    pub(crate) fn save_state(&mut self) {
        let state = self.cur().clone();
        self.states.push(state);
    }

    pub(crate) fn restore_state(&mut self) {
        // The bottom state stays.
        if self.states.len() > 1 {
            self.states.pop();
        }
    }

    pub(crate) fn combine(&mut self, other: &ExtGState) {
        self.cur_mut().ext_g_state.combine(other);
    }

    pub(crate) fn transform(&mut self, transform: Matrix) {
        let state = self.cur_mut();
        state.ctm = state.ctm.pre_concat(transform);
    }

    /// A box in the coordinates of the surface (not of the PDF page), after the current
    /// transform.
    pub(crate) fn transform_bbox(&self, bbox: Bounds) -> Bounds {
        bbox.transform(self.cur().transform())
    }
}

fn unreachable_state() -> &'static GraphicsState {
    static DEFAULT: std::sync::LazyLock<GraphicsState> =
        std::sync::LazyLock::new(GraphicsState::default);
    &DEFAULT
}
