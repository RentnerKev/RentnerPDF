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
