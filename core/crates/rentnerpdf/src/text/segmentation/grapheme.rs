use std::str::CharIndices;

use super::{GRAPHEME_RULES, Transition};

pub(in crate::text) fn grapheme_boundaries(text: &str) -> impl Iterator<Item = usize> + Clone + '_ {
    GraphemeBoundaries {
        cursor: Cursor {
            remaining: text.char_indices(),
            current: None,
        },
        start: true,
        end: text.len(),
    }
}

#[derive(Clone)]
struct Cursor<'a> {
    remaining: CharIndices<'a>,
    current: Option<(usize, u8)>,
}

impl Cursor<'_> {
    fn advance(&mut self) -> Option<(usize, u8)> {
        self.current = self
            .remaining
            .next()
            .map(|(offset, ch)| (offset, GRAPHEME_RULES.property(ch)));
        self.current
    }
}

#[derive(Clone)]
struct GraphemeBoundaries<'a> {
    cursor: Cursor<'a>,
    start: bool,
    end: usize,
}

impl Iterator for GraphemeBoundaries<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<Self::Item> {
        if self.start {
            self.start = false;
            let Some((offset, right)) = self.cursor.advance() else {
                return Some(0);
            };
            if matches!(
                GRAPHEME_RULES.transition(GRAPHEME_RULES.start, right),
                Transition::Break | Transition::NoMatch
            ) {
                return Some(offset);
            }
        }

        'scan: loop {
            let (_, left) = self.cursor.current?;
            let Some((offset, right)) = self.cursor.advance() else {
                return Some(self.end);
            };
            let mut state = match GRAPHEME_RULES.transition(left, right) {
                Transition::Break | Transition::NoMatch => return Some(offset),
                Transition::Keep => continue,
                Transition::Intermediate(state) | Transition::Index(state) => state,
            };

            // ICU4X's V1 rules use a checkpoint if a longer match fails.
            let mut checkpoint = self.cursor.clone();
            loop {
                let Some((offset, property)) = self.cursor.advance() else {
                    if matches!(
                        GRAPHEME_RULES.transition(state, GRAPHEME_RULES.end),
                        Transition::NoMatch
                    ) {
                        self.cursor = checkpoint;
                        return self.cursor.current.map(|(offset, _)| offset);
                    }
                    return Some(self.end);
                };
                match GRAPHEME_RULES.transition(state, property) {
                    Transition::Break => return Some(offset),
                    Transition::Keep => continue 'scan,
                    Transition::NoMatch => {
                        self.cursor = checkpoint;
                        return self.cursor.current.map(|(offset, _)| offset);
                    }
                    Transition::Intermediate(next) => {
                        checkpoint = self.cursor.clone();
                        state = next;
                    }
                    Transition::Index(next) => {
                        if state <= GRAPHEME_RULES.last_codepoint {
                            checkpoint = self.cursor.clone();
                        }
                        state = next;
                    }
                }
            }
        }
    }
}
