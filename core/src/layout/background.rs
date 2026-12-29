//! Images behind boxes and pages: the `background` of a node, placed by
//! `background-size`, `background-position` and `background-repeat` (CSS
//! Backgrounds 3).
//!
//! The image is placed in the padding box and, like a background color, also
//! visible below the borders.

use crate::layout::flow::EPSILON;
use crate::style::{BackgroundRepeat, BackgroundSize, BackgroundStyle, Length, PT_PER_PX};

/// The shortest side of a repeated image in points, far below what a printer
/// or a screen shows. It keeps the number of repetitions reasonable.
const MIN_TILE: f32 = 0.1;
/// Between the images on an axis with a single one. Viewers that smooth its
/// edges would mix in its other end otherwise.
const GAP: f32 = 1.0;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct BackgroundImage {
    /// Index of the image or SVG in the render's asset buffers.
    pub(super) asset: u32,
    /// Natural width and height in points; both are positive.
    natural: [f32; 2],
    style: BackgroundStyle,
    font_size: f32,
}

/// The visible images of a background.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Placement {
    pub(super) x: Tiles,
    pub(super) y: Tiles,
}

/// The visible images on one axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Tiles {
    /// Where the first one starts.
    pub(super) start: f32,
    pub(super) size: f32,
    /// From the start of one to the start of the next.
    pub(super) step: f32,
    pub(super) is_single: bool,
}

impl BackgroundImage {
    /// `width` and `height` are the natural size in CSS pixels.
    pub(super) fn new(
        asset: u32,
        [width, height]: [f32; 2],
        style: Option<&BackgroundStyle>,
        font_size: f32,
    ) -> Self {
        Self {
            asset,
            natural: [width * PT_PER_PX, height * PT_PER_PX],
            style: style.copied().unwrap_or_default(),
            font_size,
        }
    }

    /// The images that are visible between the edges `visible` (left, top,
    /// right, bottom) if the background is placed in `area`.
    pub(super) fn place(&self, area: [f32; 4], visible: [f32; 4]) -> Option<Placement> {
        let [left, top, right, bottom] = area;
        let lengths = [right - left, bottom - top];
        let [width, height] = self.size(lengths)?;
        let [x, y] = self.style.position;
        let [repeat_x, repeat_y] = self.style.repeat;
        let axis = |start: f32, length: f32, size: f32, position: Length, repeat| {
            let offset = position.resolve(length - size, self.font_size);
            Row::new(repeat, start, length, size, offset)
        };
        Some(Placement {
            x: axis(left, lengths[0], width, x, repeat_x).visible(visible[0], visible[2])?,
            y: axis(top, lengths[1], height, y, repeat_y).visible(visible[1], visible[3])?,
        })
    }

    /// The size of one image in an area of `width` × `height`; `None` for
    /// one that is too small to see.
    fn size(&self, area: [f32; 2]) -> Option<[f32; 2]> {
        let natural = self.natural;
        let ratio = natural[0] / natural[1];
        let scaled = |factor: f32| natural.map(|side| side * factor);
        let factors = [area[0] / natural[0], area[1] / natural[1]];
        let mut is_auto = [false; 2];
        let mut size = match self.style.size {
            BackgroundSize::Auto => {
                is_auto = [true; 2];
                natural
            }
            BackgroundSize::Cover => scaled(factors[0].max(factors[1])),
            BackgroundSize::Contain => scaled(factors[0].min(factors[1])),
            BackgroundSize::Lengths([width, height]) => {
                is_auto = [width.is_none(), height.is_none()];
                let resolve = |length: Length, area| length.resolve(area, self.font_size);
                match (width, height) {
                    (Some(width), Some(height)) => {
                        [resolve(width, area[0]), resolve(height, area[1])]
                    }
                    (Some(width), None) => {
                        let width = resolve(width, area[0]);
                        [width, width / ratio]
                    }
                    (None, Some(height)) => {
                        let height = resolve(height, area[1]);
                        [height * ratio, height]
                    }
                    (None, None) => natural,
                }
            }
        };
        let is_visible = |side: &f32| side.is_finite() && *side > 0.0;
        if !size.iter().all(is_visible) {
            return None;
        }
        let is_round = self
            .style
            .repeat
            .map(|repeat| repeat == BackgroundRepeat::Round);
        for axis in 0..2 {
            if is_round[axis] {
                size[axis] = area[axis] / (area[axis] / size[axis]).round().max(1.0);
            }
        }
        // An `auto` side follows the one that was rounded.
        if is_round == [true, false] && is_auto[1] {
            size[1] = size[0] / ratio;
        } else if is_round == [false, true] && is_auto[0] {
            size[0] = size[1] * ratio;
        }
        size.iter()
            .all(is_visible)
            .then(|| size.map(|side| side.max(MIN_TILE)))
    }
}

/// The images on one axis, visible or not.
struct Row {
    start: f32,
    size: f32,
    /// `None` for a single image.
    step: Option<f32>,
}

impl Row {
    /// An area of `length` from `start`, in which an image of `size` is at
    /// `offset`.
    fn new(repeat: BackgroundRepeat, start: f32, length: f32, size: f32, offset: f32) -> Self {
        let step = match repeat {
            BackgroundRepeat::Once => None,
            BackgroundRepeat::Repeat | BackgroundRepeat::Round => Some(size),
            BackgroundRepeat::Space => {
                let count = ((length + EPSILON) / size).floor();
                if count >= 2.0 {
                    return Self {
                        start,
                        size,
                        step: Some(size + (length - count * size).max(0.0) / (count - 1.0)),
                    };
                }
                None
            }
        };
        Self {
            start: start + offset,
            size,
            step,
        }
    }

    /// The images between `from` and `to`; `None` without any.
    fn visible(&self, from: f32, to: f32) -> Option<Tiles> {
        let Self { start, size, step } = *self;
        let (from, to) = (from + EPSILON, to - EPSILON);
        let Some(step) = step else {
            return (start < to && start + size > from).then_some(Tiles {
                start,
                size,
                step: size + GAP,
                is_single: true,
            });
        };
        // The first one that ends after `from`, the last that starts before `to`.
        let first = ((from - start - size) / step).floor() + 1.0;
        let last = ((to - start) / step).ceil() - 1.0;
        (from < to && first <= last).then_some(Tiles {
            start: start + first * step,
            size,
            step,
            is_single: first == last,
        })
    }
}

impl Tiles {
    pub(super) fn end(&self) -> f32 {
        self.start + self.size
    }
}
