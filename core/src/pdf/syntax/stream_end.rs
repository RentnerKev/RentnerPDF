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
mod tests;
