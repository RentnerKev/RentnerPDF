//! UAX #14 with the strict default line rules and dictionary tailoring.
//! Rule traversal is adapted from ICU4X 2.4.0 (Unicode-3.0).

use std::iter::Enumerate;
use std::slice::Iter;
use std::str::Chars;

use super::{LINE_RULES, Transition, dictionary};

// Class numbers in the ICU4X V1 line rule table.
const AI: u8 = 1;
const AL: u8 = 3;
const BK: u8 = 10;
const CJ: u8 = 12;
const CM: u8 = 14;
const CR: u8 = 16;
const H2: u8 = 21;
const H3: u8 = 22;
const HL: u8 = 23;
const ID: u8 = 25;
const JL: u8 = 29;
const JT: u8 = 30;
const JV: u8 = 31;
const LF: u8 = 32;
const NL: u8 = 33;
const NS: u8 = 34;
const NU: u8 = 35;
const SP: u8 = 47;
const ZW: u8 = 53;
const ZWJ: u8 = 54;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::text) enum WordCharacter {
    Letter,
    NonStartingLetter,
    Dictionary,
    Other,
}

/// Typographic letters and the line-break classes CSS treats like letters.
pub(in crate::text) fn word_character(character: char) -> WordCharacter {
    match LINE_RULES.property(character) {
        AI | AL | H2 | H3 | HL | ID | JL | JT | JV | NU => WordCharacter::Letter,
        CJ => WordCharacter::NonStartingLetter,
        class if class == LINE_RULES.complex => WordCharacter::Dictionary,
        NS if character.is_alphabetic() => WordCharacter::NonStartingLetter,
        _ if character.is_alphabetic() => WordCharacter::Letter,
        _ => WordCharacter::Other,
    }
}

pub(in crate::text) fn line_boundaries(text: &str) -> impl Iterator<Item = usize> + '_ {
    if text.is_ascii() {
        Boundaries::Ascii(LineBreaks::new(text, text.as_bytes().iter().enumerate()))
    } else {
        Boundaries::Unicode(LineBreaks::new(text, text.chars()))
    }
}

enum Boundaries<'a> {
    Ascii(LineBreaks<'a, Enumerate<Iter<'a, u8>>>),
    Unicode(LineBreaks<'a, Chars<'a>>),
}

impl Iterator for Boundaries<'_> {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<usize> {
        match self {
            Self::Ascii(breaks) => breaks.next(),
            Self::Unicode(breaks) => breaks.next(),
        }
    }

    fn fold<B, F>(self, initial: B, f: F) -> B
    where
        F: FnMut(B, usize) -> B,
    {
        match self {
            Self::Ascii(breaks) => breaks.fold(initial, f),
            Self::Unicode(breaks) => breaks.fold(initial, f),
        }
    }
}

trait ClassIndices: Clone {
    const MAY_USE_DICTIONARY: bool;
    fn next_class(&mut self, length: usize) -> Option<(usize, u8)>;
}

impl ClassIndices for Enumerate<Iter<'_, u8>> {
    const MAY_USE_DICTIONARY: bool = false;

    #[inline]
    fn next_class(&mut self, _: usize) -> Option<(usize, u8)> {
        self.next()
            .map(|(offset, &byte)| (offset, LINE_RULES.latin1(byte)))
    }
}

impl ClassIndices for Chars<'_> {
    const MAY_USE_DICTIONARY: bool = true;

    #[inline]
    fn next_class(&mut self, length: usize) -> Option<(usize, u8)> {
        let offset = length - self.as_str().len();
        self.next()
            .map(|character| (offset, LINE_RULES.property(character)))
    }
}

#[derive(Clone)]
struct Cursor<C> {
    tail: C,
    offset: usize,
    class: u8,
}

impl<C: ClassIndices> Cursor<C> {
    #[inline]
    fn advance(&mut self, length: usize) {
        (self.offset, self.class) = self
            .tail
            .next_class(length)
            .unwrap_or((length, LINE_RULES.end));
    }
}

struct LineBreaks<'a, C> {
    text: &'a str,
    cursor: Cursor<C>,
    start: bool,
    dictionary_start: usize,
    dictionary_offsets: std::vec::IntoIter<usize>,
}

impl<'a, C: ClassIndices> LineBreaks<'a, C> {
    fn new(text: &'a str, tail: C) -> Self {
        let mut breaks = Self {
            text,
            cursor: Cursor {
                tail,
                offset: 0,
                class: LINE_RULES.end,
            },
            start: true,
            dictionary_start: 0,
            dictionary_offsets: Vec::new().into_iter(),
        };
        breaks.advance();
        breaks
    }

    #[inline]
    fn advance(&mut self) {
        self.cursor.advance(self.text.len());
    }

    fn next_dictionary_break(&mut self) -> Option<usize> {
        self.dictionary_offsets
            .next()
            .map(|offset| self.dictionary_start + offset)
    }

    fn start_dictionary_run(&mut self, start: usize) {
        let mut next = self.cursor.clone();
        next.advance(self.text.len());
        while next.class == LINE_RULES.complex {
            self.cursor = next.clone();
            next.advance(self.text.len());
        }

        // Leave the cursor on the last character of the run. The ordinary
        // rules decide whether a break is allowed before the next character.
        let mut offsets = dictionary::breaks(&self.text[start..next.offset]);
        offsets.pop();
        self.dictionary_offsets = offsets.into_iter();
        self.dictionary_start = start;
    }

    fn resolve_lookahead(&mut self, mut state: u8, mut checkpoint_after_zwj: bool) -> bool {
        let mut checkpoint = self.cursor.clone();
        let mut previous = self.cursor.class;
        // A tentative multi-character rule may fail after a later ZWJ.
        // In that case the earlier checkpoint still allows a break.
        let tentative = state > LINE_RULES.last_codepoint;

        loop {
            self.advance();
            let class = self.cursor.class;
            if class == LINE_RULES.end {
                if LINE_RULES.transition(state, class) == Transition::NoMatch {
                    self.cursor = checkpoint;
                    return !checkpoint_after_zwj;
                }
                return true;
            }

            let after_zwj = previous == ZWJ;
            if extends_class(previous, class) {
                previous = class;
                continue;
            }

            match LINE_RULES.transition(state, class) {
                Transition::Keep => return false,
                Transition::Break => return !after_zwj,
                Transition::NoMatch => {
                    self.cursor = checkpoint;
                    return !checkpoint_after_zwj && (!after_zwj || tentative);
                }
                Transition::Intermediate(next) => {
                    checkpoint = self.cursor.clone();
                    checkpoint_after_zwj = after_zwj;
                    state = next;
                }
                Transition::Index(next) => {
                    if state <= LINE_RULES.last_codepoint {
                        checkpoint = self.cursor.clone();
                        checkpoint_after_zwj = after_zwj;
                    }
                    state = next;
                }
            }
            previous = class;
        }
    }
}

impl<C: ClassIndices> Iterator for LineBreaks<'_, C> {
    type Item = usize;

    fn next(&mut self) -> Option<Self::Item> {
        if std::mem::take(&mut self.start) {
            return Some(0);
        }
        if C::MAY_USE_DICTIONARY
            && let Some(offset) = self.next_dictionary_break()
        {
            return Some(offset);
        }
        if self.cursor.class == LINE_RULES.end {
            return None;
        }

        // LB9 treats attached marks and joiners as the base class. LB8a
        // still disallows a break immediately after a joiner.
        let mut base_class = None;
        let mut attached_zwj = false;
        loop {
            let left = self.cursor.class;
            let start = self.cursor.offset;
            self.advance();
            let right = self.cursor.class;
            if right == LINE_RULES.end {
                return Some(self.cursor.offset);
            }

            if C::MAY_USE_DICTIONARY && left == LINE_RULES.complex && right == LINE_RULES.complex {
                self.start_dictionary_run(start);
                if let Some(offset) = self.next_dictionary_break() {
                    return Some(offset);
                }
                continue;
            }

            let base = base_class.unwrap_or(left);
            let after_zwj = attached_zwj || (base_class.is_none() && base == ZWJ);
            if extends_class(base, right) {
                base_class = Some(base);
                attached_zwj = right == ZWJ;
                continue;
            }
            base_class = None;
            attached_zwj = false;

            let allowed = match LINE_RULES.transition(base, right) {
                Transition::Break | Transition::NoMatch => !after_zwj,
                Transition::Keep => false,
                Transition::Index(state) | Transition::Intermediate(state) => {
                    self.resolve_lookahead(state, after_zwj)
                }
            };
            if allowed {
                return Some(self.cursor.offset);
            }
        }
    }
}

#[inline]
fn extends_class(left: u8, right: u8) -> bool {
    matches!(right, CM | ZWJ) && !matches!(left, BK | CR | LF | NL | SP | ZW)
}

#[cfg(test)]
pub(super) fn unicode_line_boundaries(text: &str) -> impl Iterator<Item = usize> + '_ {
    LineBreaks::new(text, text.chars())
}
