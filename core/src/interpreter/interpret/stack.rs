//! The graphics state stack.

use crate::geometry::Affine;
use crate::interpreter::StrokeProps;
use crate::interpreter::interpret::state::{
    ClipType, CompositingState, PaintState, State, TextState,
};

/// A copy-on-write group of graphics state parameters.
struct Group<T> {
    // Sorted by depth, with at most one item per depth.
    items: Vec<(T, u16)>,
}

impl<T: Clone> Group<T> {
    fn new(value: T) -> Self {
        Self {
            items: vec![(value, 0)],
        }
    }

    fn get(&self, idx: u16) -> &T {
        &self.items[idx as usize].0
    }

    fn get_mut(&mut self, idx: &mut u16, depth: u16) -> &mut T {
        if self.items[*idx as usize].1 != depth {
            let value = self.items[*idx as usize].0.clone();
            self.items.push((value, depth));
            *idx = (self.items.len() - 1) as u16;
        }

        &mut self.items[*idx as usize].0
    }

    fn truncate(&mut self, idx: u16) {
        self.items.truncate(idx as usize + 1);
    }
}

/// The indexes of one state's parameters in their groups.
#[derive(Clone, Copy)]
struct Frame {
    ctm: u16,
    stroke: u16,
    fill: u16,
    stroke_props: u16,
    text: u16,
    compositing: u16,
    /// The number of clips when the state was saved, which restoring it keeps.
    clips: u32,
}

/// The graphics state stack.
pub(crate) struct StateStack<'a> {
    /// The current state.
    current: Frame,
    /// The saved states, the initial one first.
    saved: Vec<Frame>,
    // Saves beyond the maximum depth.
    // TODO: Return an error instead once interpretation is fallible.
    overflow: usize,
    ctm: Group<Affine>,
    stroke: Group<PaintState<'a>>,
    fill: Group<PaintState<'a>>,
    stroke_props: Group<StrokeProps>,
    text: Group<TextState<'a>>,
    compositing: Group<CompositingState<'a>>,
    clips: Vec<ClipType>,
}

macro_rules! accessors {
    ($get:ident, $get_mut:ident, $field:ident, $ty:ty) => {
        pub(crate) fn $get(&self) -> &$ty {
            self.$field.get(self.current.$field)
        }

        pub(crate) fn $get_mut(&mut self) -> &mut $ty {
            let depth = self.depth();
            self.$field.get_mut(&mut self.current.$field, depth)
        }
    };
}

impl<'a> StateStack<'a> {
    pub(crate) fn new(state: State<'a>) -> Self {
        Self {
            current: Frame {
                ctm: 0,
                stroke: 0,
                fill: 0,
                stroke_props: 0,
                text: 0,
                compositing: 0,
                clips: 0,
            },
            saved: Vec::new(),
            overflow: 0,
            ctm: Group::new(state.ctm),
            stroke: Group::new(state.stroke),
            fill: Group::new(state.fill),
            stroke_props: Group::new(state.stroke_props),
            text: Group::new(state.text_state),
            compositing: Group::new(state.compositing),
            clips: Vec::new(),
        }
    }

    /// The depth of the current state; `save` keeps it within `u16`.
    fn depth(&self) -> u16 {
        u16::try_from(self.saved.len()).unwrap_or(u16::MAX)
    }

    accessors!(ctm, ctm_mut, ctm, Affine);
    accessors!(stroke, stroke_mut, stroke, PaintState<'a>);
    accessors!(fill, fill_mut, fill, PaintState<'a>);
    accessors!(stroke_props, stroke_props_mut, stroke_props, StrokeProps);
    accessors!(text, text_mut, text, TextState<'a>);
    accessors!(
        compositing,
        compositing_mut,
        compositing,
        CompositingState<'a>
    );

    /// The number of states, including the initial one.
    pub(crate) fn len(&self) -> usize {
        self.saved.len() + 1 + self.overflow
    }

    pub(crate) fn save(&mut self) {
        if self.saved.len() >= usize::from(u16::MAX) {
            self.overflow += 1;
            return;
        }

        self.saved.push(self.current);
        self.current.clips = u32::try_from(self.clips.len()).unwrap_or(u32::MAX);
    }

    /// The number of clips to keep when restoring, or `None` if there is nothing to restore.
    pub(crate) fn restore_target_clips(&self) -> Option<usize> {
        if self.overflow > 0 {
            return Some(self.clips.len());
        }

        (!self.saved.is_empty()).then_some(self.current.clips as usize)
    }

    /// Restore the previous state. Excess clips must have been popped already.
    pub(crate) fn restore(&mut self) {
        if self.overflow > 0 {
            self.overflow -= 1;
            return;
        }

        let Some(previous) = self.saved.pop() else {
            return;
        };

        self.current = previous;
        self.ctm.truncate(previous.ctm);
        self.stroke.truncate(previous.stroke);
        self.fill.truncate(previous.fill);
        self.stroke_props.truncate(previous.stroke_props);
        self.text.truncate(previous.text);
        self.compositing.truncate(previous.compositing);
    }

    pub(crate) fn push_clip(&mut self, clip: ClipType) {
        self.clips.push(clip);
    }

    pub(crate) fn pop_clip(&mut self) -> Option<ClipType> {
        self.clips.pop()
    }

    pub(crate) fn num_clips(&self) -> usize {
        self.clips.len()
    }

    /// A copy of the current state.
    pub(crate) fn snapshot(&self) -> State<'a> {
        State {
            ctm: *self.ctm(),
            stroke: self.stroke().clone(),
            fill: self.fill().clone(),
            stroke_props: self.stroke_props().clone(),
            text_state: self.text().clone(),
            compositing: self.compositing().clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StateStack;
    use crate::geometry::Affine;
    use crate::interpreter::interpret::state::{ClipType, State};

    fn stack() -> StateStack<'static> {
        StateStack::new(State::new(Affine::IDENTITY))
    }

    #[test]
    fn restoring_brings_back_the_saved_state() {
        let mut stack = stack();
        assert_eq!(stack.len(), 1);
        assert_eq!(stack.restore_target_clips(), None);

        *stack.ctm_mut() = Affine::scale(2.0);
        stack.save();
        stack.save();
        *stack.ctm_mut() = Affine::scale(3.0);
        assert_eq!(*stack.ctm(), Affine::scale(3.0));
        assert_eq!(stack.len(), 3);

        stack.restore();
        assert_eq!(*stack.ctm(), Affine::scale(2.0));
        stack.restore();
        assert_eq!(*stack.ctm(), Affine::scale(2.0));

        // The initial state stays.
        stack.restore();
        assert_eq!(stack.len(), 1);
        assert_eq!(*stack.ctm(), Affine::scale(2.0));
    }

    #[test]
    fn restoring_keeps_the_clips_of_the_saved_state() {
        let mut stack = stack();
        stack.push_clip(ClipType::Real);
        stack.save();
        stack.push_clip(ClipType::Dummy);
        stack.push_clip(ClipType::Real);
        stack.save();
        assert_eq!(stack.restore_target_clips(), Some(3));
        stack.restore();
        assert_eq!(stack.restore_target_clips(), Some(1));
    }

    #[test]
    fn saves_beyond_the_maximum_depth_are_counted() {
        let mut stack = stack();
        for _ in 0..=u16::MAX {
            stack.save();
        }
        *stack.ctm_mut() = Affine::scale(4.0);
        assert_eq!(stack.len(), usize::from(u16::MAX) + 2);
        stack.push_clip(ClipType::Real);
        // The save past the limit restores nothing, not even its clips.
        assert_eq!(stack.restore_target_clips(), Some(1));
        stack.restore();
        assert_eq!(*stack.ctm(), Affine::scale(4.0));
        stack.restore();
        assert_eq!(*stack.ctm(), Affine::IDENTITY);
    }
}
