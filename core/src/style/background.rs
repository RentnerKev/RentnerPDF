//! `background-size`, `background-position` and `background-repeat`: how the
//! image of a node's `background` lies behind its box.

use super::decl::Decl;
use super::position::parse_background_position;
use super::units::{Length, UnitContext};
use super::utilities::parse_length;
use super::values::split_whitespace_top_level;

/// `background-size`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum BackgroundSize {
    /// The natural size of the image.
    #[default]
    Auto,
    Cover,
    Contain,
    /// Width and height; `None` is `auto` and keeps the ratio of the image.
    Lengths([Option<Length>; 2]),
}

/// `background-repeat` on one axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BackgroundRepeat {
    #[default]
    Repeat,
    Once,
    /// Repeated whole, with a changed size.
    Round,
    /// Repeated whole, with space in between.
    Space,
}

/// How the image behind a box is placed; the default is the one of CSS.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct BackgroundStyle {
    pub(crate) size: BackgroundSize,
    /// Percentages refer to the space that the image leaves in the box.
    pub(crate) position: [Length; 2],
    pub(crate) repeat: [BackgroundRepeat; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum BackgroundDecl {
    Size(BackgroundSize),
    Position([Length; 2]),
    Repeat([BackgroundRepeat; 2]),
}

impl BackgroundStyle {
    pub(super) fn apply(&mut self, decl: BackgroundDecl) {
        match decl {
            BackgroundDecl::Size(size) => self.size = size,
            BackgroundDecl::Position(position) => self.position = position,
            BackgroundDecl::Repeat(repeat) => self.repeat = repeat,
        }
    }
}

/// `cover`, `contain`, or one or two lengths, percentages and `auto`.
pub(super) fn parse_size(text: &str, units: &UnitContext) -> Option<Decl> {
    let axis = |word: &str| {
        if word.eq_ignore_ascii_case("auto") {
            return Some(None);
        }
        let length = parse_length(word, units)?;
        let is_negative = length.pt < 0.0 || length.percent < 0.0 || length.em < 0.0;
        (!is_negative).then_some(Some(length))
    };
    let size = match split_whitespace_top_level(text).as_slice() {
        [word] if word.eq_ignore_ascii_case("cover") => BackgroundSize::Cover,
        [word] if word.eq_ignore_ascii_case("contain") => BackgroundSize::Contain,
        [width] => BackgroundSize::Lengths([axis(width)?, None]),
        [width, height] => BackgroundSize::Lengths([axis(width)?, axis(height)?]),
        _ => return None,
    };
    let size = match size {
        BackgroundSize::Lengths([None, None]) => BackgroundSize::Auto,
        size => size,
    };
    Some(Decl::Background(BackgroundDecl::Size(size)))
}

pub(super) fn parse_place(text: &str, units: &UnitContext) -> Option<Decl> {
    let position = parse_background_position(&split_whitespace_top_level(text), units)?;
    Some(Decl::Background(BackgroundDecl::Position(position)))
}
