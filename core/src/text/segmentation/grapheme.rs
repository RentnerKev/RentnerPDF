use super::{GRAPHEME_RULES, Transition};

pub(in crate::text) fn grapheme_boundaries(text: &str) -> impl Iterator<Item = usize> + Clone + '_ {
    GraphemeBoundaries {
        cursor: Cursor {
            text,
            next: 0,
            current: None,
        },
        start: true,
    }
}

#[derive(Clone)]
struct Cursor<'a> {
    text: &'a str,
    next: usize,
    current: Option<(usize, u8)>,
}

impl Cursor<'_> {
    #[inline]
    fn advance(&mut self) -> Option<(usize, u8)> {
        let offset = self.next;
        self.current = self.text[offset..].chars().next().map(|ch| {
            self.next += ch.len_utf8();
            (offset, GRAPHEME_RULES.property(ch))
        });
        self.current
    }

    #[inline]
    fn advance_ascii_pair(&mut self, offset: usize) -> Option<usize> {
        let [left, right, ..] = self.text.as_bytes().get(offset..)? else {
            return None;
        };
        // CR followed by LF is the only ASCII pair without a boundary.
        if !left.is_ascii() || !right.is_ascii() || *left == b'\r' {
            return None;
        }
        let right_offset = offset + 1;
        self.next = right_offset + 1;
        self.current = Some((right_offset, GRAPHEME_RULES.latin1(*right)));
        Some(right_offset)
    }
}

#[derive(Clone)]
struct GraphemeBoundaries<'a> {
    cursor: Cursor<'a>,
    start: bool,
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
            let (left_offset, left) = self.cursor.current?;
            if let Some(offset) = self.cursor.advance_ascii_pair(left_offset) {
                return Some(offset);
            }
            let Some((offset, right)) = self.cursor.advance() else {
                return Some(self.cursor.text.len());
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
                    return Some(self.cursor.text.len());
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
