//! Where the data of a stream ends.
//!
//! Stream data ends at its `/Length` if `endstream` follows there, and before the next
//! `endstream` if not. Searching for that keyword anew for every stream with a wrong length
//! takes time quadratic in the size of the file when the next one is far away or missing.
//! [`StreamEnds`] remembers what the searches in a buffer have passed over, so that all of
//! them together read each byte once.

use std::collections::BTreeMap;

use super::lexer::is_white;
use super::model::find;

const KEYWORD: &[u8] = b"endstream";

/// How much white space after a stated length is read directly. Longer white space is looked
/// up like the keyword, as any number of lengths can lead into it.
const NEAR: usize = 32;

/// The end of a stream's data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StreamEnd {
    /// The end of the data.
    pub(crate) data: usize,
    /// The position after the `endstream` keyword.
    pub(crate) after: usize,
}

/// An `endstream` keyword.
#[derive(Clone, Copy, Debug)]
pub(super) struct Keyword {
    position: usize,
    /// The start of the white space before the keyword.
    white_space: usize,
}

impl Keyword {
    /// The end of data that starts at `start` and has no valid length.
    pub(super) fn data_end(self, start: usize) -> usize {
        self.white_space.max(start)
    }
}

/// Bytes that a search passed over.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    /// The position of the keyword that ended the search, or the end of the buffer.
    last: usize,
    keyword: Option<Keyword>,
}

/// The `endstream` keywords found in a buffer so far.
#[derive(Debug, Default)]
pub(crate) struct StreamEnds {
    /// Disjoint stretches by their first byte.
    stretches: BTreeMap<usize, Stretch>,
    searched: usize,
}

impl StreamEnds {
    /// Where the data ends that starts at `start` of `data` and should be `length` bytes long.
    /// `None` without an `endstream` after it. Every call takes the same `data`.
    pub(crate) fn find(
        &mut self,
        data: &[u8],
        start: usize,
        length: Option<usize>,
    ) -> Option<StreamEnd> {
        let stated = length
            .and_then(|length| start.checked_add(length))
            .and_then(|end| Some((end, self.after_white_space(data, end)?)));
        let (end, keyword) = match stated {
            Some(stated) => stated,
            None => {
                let keyword = self.next(data, start)?;
                (keyword.data_end(start), keyword.position)
            }
        };
        Some(StreamEnd {
            data: end,
            after: keyword + KEYWORD.len(),
        })
    }

    /// The position of the `endstream` that follows `from` after nothing but white space.
    pub(super) fn after_white_space(&mut self, data: &[u8], from: usize) -> Option<usize> {
        let rest = data.get(from..)?;
        match rest.iter().take(NEAR).position(|&byte| !is_white(byte)) {
            Some(offset) => rest
                .get(offset..)?
                .starts_with(KEYWORD)
                .then_some(from + offset),
            None => self
                .next(data, from)
                .filter(|keyword| keyword.white_space <= from)
                .map(|keyword| keyword.position),
        }
    }

    /// The first `endstream` at or after `from`.
    pub(super) fn next(&mut self, data: &[u8], from: usize) -> Option<Keyword> {
        if from > data.len() {
            return None;
        }
        if let Some((_, stretch)) = self.stretches.range(..=from).next_back()
            && from <= stretch.last
        {
            return stretch.keyword;
        }

        // Search up to the next stretch, whose keyword is the next one if there is none before.
        let following = self
            .stretches
            .range(from..)
            .next()
            .map(|(&first, &stretch)| (first, stretch));
        let limit = following.map_or(data.len(), |(first, _)| first);
        // A keyword before the limit can reach over it.
        let window = data.get(..limit.saturating_add(KEYWORD.len() - 1).min(data.len()))?;
        let stretch = if let Some(position) = find(window, from, KEYWORD) {
            let white_space = data
                .get(..position)?
                .iter()
                .rposition(|&byte| !is_white(byte))
                .map_or(0, |last| last + 1);
            self.searched += position - from + position - white_space;
            Stretch {
                last: position,
                keyword: Some(Keyword {
                    position,
                    white_space,
                }),
            }
        } else {
            self.searched += limit - from;
            if let Some((first, stretch)) = following {
                self.stretches.remove(&first);
                stretch
            } else {
                Stretch {
                    last: limit,
                    keyword: None,
                }
            }
        };
        self.stretches.insert(from, stretch);
        stretch.keyword
    }

    /// The bytes all searches so far have read.
    pub(super) fn searched(&self) -> usize {
        self.searched
    }
}

#[cfg(test)]
mod tests {
    use super::{StreamEnd, StreamEnds};

    /// What a search from `start` finds without knowing of any other.
    fn plain(data: &[u8], start: usize, length: Option<usize>) -> Option<StreamEnd> {
        let white = |byte: &u8| b"\0\t\n\x0c\r ".contains(byte);
        if let Some(end) = length.map(|length| start + length)
            && let Some(rest) = data.get(end..)
            && let Some(offset) = rest.iter().position(|byte| !white(byte))
            && rest[offset..].starts_with(b"endstream")
        {
            return Some(StreamEnd {
                data: end,
                after: end + offset + 9,
            });
        }
        let rest = data.get(start..)?;
        let position = rest.windows(9).position(|window| window == b"endstream")?;
        let length = rest[..position]
            .iter()
            .rposition(|byte| !white(byte))
            .map_or(0, |last| last + 1);
        Some(StreamEnd {
            data: start + length,
            after: start + position + 9,
        })
    }

    #[test]
    fn searches_in_any_order_match_a_plain_search() {
        let mut data = b"a endstream  endstreamendstrea \n\0 endstream\r\n".to_vec();
        data.extend([b' '; 100]);
        data.extend(b"endstream b endstrea");
        data.extend([b'\n'; 50]);
        let positions = data.len() + 3;
        // Steps coprime to the number of positions visit all of them, each in another order.
        for step in [1, positions - 1, 7, 31, 64] {
            let mut ends = StreamEnds::default();
            for index in 0..2 * positions {
                let start = index * step % positions;
                for length in [None, Some(0), Some(5), Some(40), Some(usize::MAX)] {
                    let expected = plain(&data, start, length.filter(|&length| length < 1000));
                    let found = ends.find(&data, start, length);
                    assert_eq!(found, expected, "{start} {length:?} step {step}");
                }
            }
            // The bytes once, and once more the white space before the keywords.
            assert!(
                ends.searched() <= 2 * data.len(),
                "{} bytes",
                ends.searched()
            );
        }
    }

    #[test]
    fn long_white_space_is_searched_once() {
        let mut data = b"stream\n".repeat(1000);
        let white_space = data.len();
        data.extend([b' '; 10_000]);
        for tail in [&b"endstream"[..], b"x"] {
            let data = [&data[..], tail].concat();
            let mut ends = StreamEnds::default();
            for start in (0..white_space).step_by(7) {
                let end = ends.find(&data, start, Some(white_space - start));
                assert_eq!(end.is_some(), tail == b"endstream");
            }
            assert!(
                ends.searched() <= 2 * data.len(),
                "{} bytes",
                ends.searched()
            );
        }
    }
}
