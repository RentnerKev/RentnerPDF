//! UTF-8 grapheme and line boundaries for shaping and hyphenation.
//! The generated rule tables reproduce the ICU4X 2.4.0 default behavior.

mod dictionary;
mod grapheme;
mod line;
mod tables;
#[cfg(test)]
mod tests;

#[cfg(any(test, not(feature = "line-break-dictionaries")))]
pub(crate) use dictionary::supplied as dictionaries;
pub(super) use grapheme::grapheme_boundaries;
pub(super) use line::{WordCharacter, line_boundaries, word_character};

use super::property::Property;
use tables::{GRAPHEME_RULES, LINE_RULES};

struct Rules {
    properties: Property,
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
        self.properties.get(character)
    }

    #[inline]
    fn latin1(&self, byte: u8) -> u8 {
        self.properties.latin1(byte)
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
