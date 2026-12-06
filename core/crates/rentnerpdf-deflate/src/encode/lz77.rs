use crate::WINDOW;

use super::{Frequencies, Token};

pub(super) const MAX_MATCH: u16 = 258;

const HASH_BYTES: usize = 4;
const MAX_HASH_BITS: u32 = 15;
const MAX_CHAIN: usize = 48;
const MAX_LAZY_LENGTH: u16 = 32;
const MAX_INSERT_LENGTH: u16 = 32;
const GOOD_LENGTH: usize = 192;
const NICE_LENGTH: usize = MAX_MATCH as usize;

#[derive(Clone, Copy)]
struct Match {
    length: u16,
    distance: u16,
}

#[derive(Clone, Copy)]
struct Prefix {
    word: u32,
    hash: usize,
}

#[derive(Default)]
pub(super) struct MatchFinder {
    // Heads are positions relative to origin, plus one. Links are backward
    // distances, so they stay valid when the heads are rebased.
    heads: Vec<u16>,
    previous: Vec<u16>,
    previous_mask: usize,
    origin: u64,
    hash_shift: u32,
}

impl MatchFinder {
    pub(super) fn reset(&mut self, input_len: usize) {
        let history = input_len.min(WINDOW).next_power_of_two();
        let hash_bits = history.trailing_zeros().clamp(4, MAX_HASH_BITS);
        self.heads.clear();
        self.heads.resize(1 << hash_bits, 0);
        if self.previous.len() < history {
            self.previous.resize(history, 0);
        }
        self.previous_mask = history - 1;
        self.origin = 0;
        self.hash_shift = u32::BITS - hash_bits;
    }

    pub(super) fn tokenize(
        &mut self,
        input: &[u8],
        start: usize,
        base: u64,
        tokens: &mut Vec<Token>,
    ) -> Frequencies {
        tokens.clear();
        let mut stats = Frequencies::new();

        // Reinsert the history positions whose lookahead crossed the block edge.
        self.insert_range(input, start.saturating_sub(HASH_BYTES - 1)..start, base);

        let mut position = start;
        let mut pending = None;
        while let Some(bytes) = input[position..].first_chunk::<HASH_BYTES>() {
            let current = base + position as u64;
            let target = &input[position..];
            let (prefix, found) = pending.take().map_or_else(
                || (self.prefix(bytes), None),
                |(prefix, found)| (prefix, Some(found)),
            );
            let distance = self.insert(current, prefix.hash);
            let found = found.or_else(|| self.find(input, position, current, prefix, distance));
            if let Some(found) = found {
                let mut insert_start = position + 1;
                if found.length < MAX_LAZY_LENGTH
                    && let Some(bytes) = target[1..].first_chunk::<HASH_BYTES>()
                {
                    let prefix = self.prefix(bytes);
                    let distance = self.distance(current + 1, prefix.hash);
                    if let Some(next) = self
                        .find(input, position + 1, current + 1, prefix, distance)
                        .filter(|next| next.length > found.length)
                    {
                        tokens.push(stats.literal(input[position]));
                        pending = Some((prefix, next));
                        position += 1;
                        continue;
                    }
                    self.insert(current + 1, prefix.hash);
                    insert_start += 1;
                }

                tokens.push(stats.matched(found.length, found.distance));
                let next_position = position + usize::from(found.length);
                if found.length > MAX_INSERT_LENGTH {
                    // An overlapping match repeats every distance bytes. A
                    // skipped prefix has a whole search chain of newer copies,
                    // all of which stay in the window longer than that prefix.
                    let keep = MAX_CHAIN * usize::from(found.distance) + HASH_BYTES - 1;
                    insert_start = insert_start.max(next_position.saturating_sub(keep));
                }
                self.insert_range(input, insert_start..next_position, base);
                position = next_position;
            } else {
                tokens.push(stats.literal(input[position]));
                position += 1;
            }
        }
        tokens.extend(input[position..].iter().map(|&byte| stats.literal(byte)));
        stats
    }

    fn prefix(&self, bytes: &[u8; HASH_BYTES]) -> Prefix {
        let word = u32::from_le_bytes(*bytes);
        let hash = (word.swap_bytes().wrapping_mul(0x1e35_a7bd) >> self.hash_shift) as usize;
        Prefix { word, hash }
    }

    fn insert_range(&mut self, input: &[u8], range: std::ops::Range<usize>, base: u64) {
        let end = range.end.min(input.len().saturating_sub(HASH_BYTES - 1));
        if range.start >= end {
            return;
        }
        let start = base + range.start as u64;
        let last = base + (end - 1) as u64;
        if last - self.origin >= u64::from(u16::MAX) {
            self.rebase(start - WINDOW as u64);
        }
        let first = (start - self.origin + 1) as u16;
        for (offset, bytes) in input[range.start..end + HASH_BYTES - 1]
            .array_windows::<HASH_BYTES>()
            .enumerate()
        {
            let slot = (start as usize).wrapping_add(offset) & self.previous_mask;
            let hash = self.prefix(bytes).hash;
            self.insert_at(first + offset as u16, hash, slot);
        }
    }

    #[inline]
    fn insert(&mut self, position: u64, hash: usize) -> u16 {
        if position - self.origin >= u64::from(u16::MAX) {
            self.rebase(position - WINDOW as u64);
        }
        let current = (position - self.origin + 1) as u16;
        let slot = position as usize & self.previous_mask;
        self.insert_at(current, hash, slot)
    }

    #[inline]
    fn insert_at(&mut self, current: u16, hash: usize, slot: usize) -> u16 {
        let head = std::mem::replace(&mut self.heads[hash], current);
        let distance = if head == 0 { u16::MAX } else { current - head };
        self.previous[slot] = distance;
        distance
    }

    fn distance(&self, position: u64, hash: usize) -> u16 {
        let head = self.heads[hash];
        if head == 0 {
            u16::MAX
        } else {
            (position - self.origin + 1 - u64::from(head)) as u16
        }
    }

    #[cold]
    fn rebase(&mut self, origin: u64) {
        let shift = (origin - self.origin) as u16;
        for head in &mut self.heads {
            *head = head.saturating_sub(shift);
        }
        self.origin = origin;
    }

    fn find(
        &self,
        input: &[u8],
        position: usize,
        current: u64,
        prefix: Prefix,
        distance: u16,
    ) -> Option<Match> {
        let mut distance = usize::from(distance);
        if distance > WINDOW {
            return None;
        }
        let limit = (input.len() - position).min(usize::from(MAX_MATCH));
        let target = &input[position..position + limit];
        let mut best = HASH_BYTES - 1;
        let mut found = None;
        let mut remaining = MAX_CHAIN;
        while remaining != 0 && distance <= WINDOW {
            remaining -= 1;
            let source = &input[position - distance..position - distance + limit];
            // Reject candidates with a different prefix or a mismatch at the
            // first byte they would need to match to beat the best result.
            if source[best] == target[best]
                && let Some(bytes) = source.first_chunk::<HASH_BYTES>()
                && u32::from_le_bytes(*bytes) == prefix.word
            {
                let length = match_length(source, target);
                if length > best {
                    best = length;
                    found = Some(Match {
                        length: length as u16,
                        distance: distance as u16,
                    });
                    if length >= limit.min(NICE_LENGTH) {
                        break;
                    }
                    if length >= GOOD_LENGTH && distance < length {
                        remaining = remaining.min(MAX_CHAIN / 4);
                    }
                }
            }
            let slot = (current as usize).wrapping_sub(distance) & self.previous_mask;
            distance += usize::from(self.previous[slot]);
        }
        found
    }
}

fn match_length(source: &[u8], target: &[u8]) -> usize {
    let (source_words, _) = source[HASH_BYTES..].as_chunks::<8>();
    let (target_words, tail) = target[HASH_BYTES..].as_chunks::<8>();
    for (index, (left, right)) in source_words.iter().zip(target_words).enumerate() {
        let mismatch = u64::from_le_bytes(*left) ^ u64::from_le_bytes(*right);
        if mismatch != 0 {
            return HASH_BYTES + 8 * index + mismatch.trailing_zeros() as usize / 8;
        }
    }
    if tail.is_empty() {
        return target.len();
    }

    // Read a full word at the end, overlapping bytes already compared.
    if let (Some(left), Some(right)) = (source.last_chunk::<8>(), target.last_chunk::<8>()) {
        let mismatch = u64::from_le_bytes(*left) ^ u64::from_le_bytes(*right);
        return target.len() - 8 + mismatch.trailing_zeros() as usize / 8;
    }
    if let (Some(left), Some(right)) = (
        source.last_chunk::<HASH_BYTES>(),
        target.last_chunk::<HASH_BYTES>(),
    ) {
        let mismatch = u32::from_le_bytes(*left) ^ u32::from_le_bytes(*right);
        return target.len() - HASH_BYTES + mismatch.trailing_zeros() as usize / 8;
    }
    HASH_BYTES
}
