//! UTF-8 grapheme and line boundaries for shaping and hyphenation.
//! The generated rule tables reproduce the ICU4X 2.4.0 default behavior.

mod dictionary;
mod grapheme;
mod line;
mod tables;
#[cfg(test)]
mod tests;

pub(super) use grapheme::grapheme_boundaries;
pub(super) use line::line_boundaries;

use tables::{GRAPHEME_RULES, LINE_RULES};

struct Rules {
    ascii: &'static [u8; 128],
    /// Ranges start at U+0080. The start scalar occupies the upper bits and
    /// the property occupies the low byte.
    ranges: &'static [u32],
    states: &'static [u8],
    width: u8,
    last_codepoint: u8,
    start: u8,
    end: u8,
    complex: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Transition {
    Break,
    Keep,
    NoMatch,
    Intermediate(u8),
    Index(u8),
}

impl Rules {
    #[inline]
    fn property(&self, character: char) -> u8 {
        let code = u32::from(character);
        if character.is_ascii() {
            return self.ascii[code as usize];
        }
        let index = self.ranges.partition_point(|&entry| entry >> 8 <= code);
        self.ranges[index - 1] as u8
    }

    #[inline]
    fn transition(&self, left: u8, right: u8) -> Transition {
        let index = usize::from(left) * usize::from(self.width) + usize::from(right);
        match self.states[index] {
            253 => Transition::Break,
            254 => Transition::NoMatch,
            255 => Transition::Keep,
            state @ 120..=252 => Transition::Intermediate(state - 120),
            state => Transition::Index(state),
        }
    }
}
