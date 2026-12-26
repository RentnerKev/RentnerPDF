//! Where boxes and tracks sit in a larger or smaller box (CSS Box Alignment 3).

/// `align-items`, `align-self`, `justify-items` and `justify-self`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    /// `auto`, and `normal` for `align-items` and `justify-items`.
    Auto,
    Baseline,
    Stretch,
    At(Alignment),
}

/// `justify-content` and `align-content`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Distribute {
    Normal,
    Stretch,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
    At(Alignment),
}

/// A position on one axis. The start of a reversed flex container
/// (`flex-row-reverse`, `flex-wrap-reverse`) is at the end of the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Alignment {
    /// `flex-start` and `flex-end`: along the direction of the container.
    Start,
    End,
    Center,
    /// `start` and `end`: of the box, however the container runs.
    BoxStart,
    BoxEnd,
    /// `safe center` and its like: at the start of the box if there is not
    /// enough room, so that the content does not leave it there.
    SafeCenter,
    SafeEnd,
    SafeBoxEnd,
}

impl Alignment {
    /// The distance from the start of the container, which has `free` space
    /// left, or lacks it.
    pub(crate) fn offset(self, free: f32, reversed: bool) -> f32 {
        let box_start = if reversed { free } else { 0.0 };
        match self {
            Self::SafeCenter | Self::SafeEnd | Self::SafeBoxEnd if free < 0.0 => box_start,
            Self::Start => 0.0,
            Self::End | Self::SafeEnd => free,
            Self::Center | Self::SafeCenter => free / 2.0,
            Self::BoxStart => box_start,
            Self::BoxEnd | Self::SafeBoxEnd => free - box_start,
        }
    }
}
