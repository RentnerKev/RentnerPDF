use crate::WINDOW;

use super::{Frequencies, Token};

pub(super) const MAX_MATCH: u16 = 258;

const HASH_BYTES: usize = 4;
const MAX_HASH_BITS: u32 = 15;
const LARGE_BINARY_HASH_BITS: u32 = 17;
const MAX_CHAIN: usize = 48;
const MAX_LAZY_LENGTH: u16 = 32;
const TEXT_MAX_CHAIN: usize = 32;
const TEXT_MAX_LAZY_LENGTH: u16 = 24;
const TEXT_SAMPLE: usize = 256;
const MAX_PERIOD: usize = 256;
const MAX_INSERT_LENGTH: u16 = 32;
const GOOD_LENGTH: usize = 192;
const NICE_LENGTH: usize = MAX_MATCH as usize;

#[derive(Clone, Copy)]
struct Match {
    length: u16,
    distance: u16,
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
    text: bool,
    period: Option<usize>,
}

impl MatchFinder {
    pub(super) fn reset(&mut self, input: &[u8]) {
        let history = input.len().min(WINDOW).next_power_of_two();
        // A printable prefix favors longer keys once the history can fill:
        // many short runs in text recur with different suffixes. Keep short
        // matches in small or binary streams. Both entry points classify the
        // same first block when it is ready to encode.
        self.text = input.len() >= WINDOW && is_text(&input[..TEXT_SAMPLE]);
        // A wider table keeps unrelated four-byte raster and binary keys out
        // of the same chain. The links themselves still occupy two bytes.
        let hash_bits = if !self.text && input.len() >= WINDOW {
            LARGE_BINARY_HASH_BITS
        } else {
            history.trailing_zeros().clamp(4, MAX_HASH_BITS)
        };
        self.heads.clear();
        self.heads.resize(1 << hash_bits, 0);
        if self.previous.len() < history {
            self.previous.resize(history, 0);
        }
        self.previous_mask = history - 1;
        self.origin = 0;
        self.hash_shift = u32::BITS - hash_bits;
        self.period = None;
    }

    pub(super) fn tokenize(
        &mut self,
        input: &[u8],
        start: usize,
        base: u64,
        tokens: &mut Vec<Token>,
    ) -> Frequencies {
        let data = &input[start..];
        let continuing = self.period.filter(|&period| {
            start >= period && data == &input[start - period..input.len() - period]
        });
        let period = continuing.or_else(|| find_period(data));
        let seed = period
            .filter(|&period| {
                continuing.is_none()
                    && (start < period || input[start - period..start] != data[..period])
            })
            .unwrap_or(0);

        let mut stats = if period.is_some() && seed == 0 {
            tokens.clear();
            Frequencies::new()
        } else {
            if self.period.is_some() {
                // Periodic blocks left the dictionary untouched. Relink the
                // retained history before using it again.
                self.origin = base;
                self.heads.fill(0);
                if self.text {
                    self.insert_range::<8, 1>(input, 0..start.saturating_sub(7), base);
                } else {
                    self.insert_range::<4, 1>(input, 0..start.saturating_sub(3), base);
                }
            }
            let end = if seed == 0 { input.len() } else { start + seed };
            self.tokenize_regular(&input[..end], start, base, tokens)
        };
        self.period = period;
        if let Some(period) = period {
            for chunk in data[seed..].chunks(usize::from(MAX_MATCH)) {
                if chunk.len() < 3 {
                    tokens.extend(chunk.iter().map(|&byte| stats.literal(byte)));
                } else {
                    tokens.push(stats.matched(chunk.len() as u16, period as u16));
                }
            }
        }
        stats
    }

    fn tokenize_regular(
        &mut self,
        input: &[u8],
        start: usize,
        base: u64,
        tokens: &mut Vec<Token>,
    ) -> Frequencies {
        if self.text {
            self.tokenize_block::<8>(input, start, base, tokens)
        } else {
            self.tokenize_block::<4>(input, start, base, tokens)
        }
    }

    fn tokenize_block<const BYTES: usize>(
        &mut self,
        input: &[u8],
        start: usize,
        base: u64,
        tokens: &mut Vec<Token>,
    ) -> Frequencies {
        let (minimum, max_chain, max_lazy) = if BYTES == 8 {
            (7, TEXT_MAX_CHAIN, TEXT_MAX_LAZY_LENGTH)
        } else {
            (4, MAX_CHAIN, MAX_LAZY_LENGTH)
        };
        tokens.clear();
        let mut stats = Frequencies::new();

        // Reinsert the history positions whose lookahead crossed the block edge.
        self.insert_range::<BYTES, 1>(input, start.saturating_sub(BYTES - 1)..start, base);

        let mut position = start;
        let mut pending = None;
        while let Some(bytes) = input[position..].first_chunk::<BYTES>() {
            let current = base + position as u64;
            let target = &input[position..];
            let (hash, found) = pending.take().map_or_else(
                || (self.hash(bytes), None),
                |(hash, found)| (hash, Some(found)),
            );
            let distance = self.insert(current, hash);
            let found = found
                .or_else(|| self.find::<BYTES>(input, position, current, distance, minimum - 1));
            if let Some(found) = found {
                let mut insert_start = position + 1;
                if found.length < max_lazy
                    && let Some(bytes) = target[1..].first_chunk::<BYTES>()
                {
                    let hash = self.hash(bytes);
                    let distance = self.distance(current + 1, hash);
                    if let Some(next) = self.find::<BYTES>(
                        input,
                        position + 1,
                        current + 1,
                        distance,
                        usize::from(found.length),
                    ) {
                        tokens.push(stats.literal(input[position]));
                        pending = Some((hash, next));
                        position += 1;
                        continue;
                    }
                    self.insert(current + 1, hash);
                    insert_start += 1;
                }

                tokens.push(stats.matched(found.length, found.distance));
                let next_position = position + usize::from(found.length);
                if found.length > MAX_INSERT_LENGTH {
                    // An overlapping match repeats every distance bytes. A
                    // skipped prefix has a whole search chain of newer copies,
                    // all of which stay in the window longer than that prefix.
                    let keep = max_chain * usize::from(found.distance) + BYTES - 1;
                    insert_start = insert_start.max(next_position.saturating_sub(keep));
                    if found.distance == 1 {
                        let run_end = next_position - (BYTES - 1);
                        self.insert_run(base + insert_start as u64, base + run_end as u64, hash);
                        insert_start = run_end;
                    }
                }
                if BYTES == 8 && found.length >= MAX_INSERT_LENGTH {
                    // Retain every other key in the interior of a long text
                    // match and every key next to its end.
                    let end = next_position - BYTES;
                    self.insert_range::<BYTES, 2>(input, insert_start..end, base);
                    insert_start = insert_start.max(end);
                }
                self.insert_range::<BYTES, 1>(input, insert_start..next_position, base);
                position = next_position;
            } else {
                tokens.push(stats.literal(input[position]));
                position += 1;
            }
        }
        tokens.extend(input[position..].iter().map(|&byte| stats.literal(byte)));
        stats
    }

    fn hash<const BYTES: usize>(&self, bytes: &[u8; BYTES]) -> usize {
        let mut word = [0; 8];
        word[..BYTES].copy_from_slice(bytes);
        if BYTES == 8 {
            // Read eight bytes at once, but key on seven so a seven-byte
            // match still reaches its chain.
            let key = u64::from_be_bytes(word) & !0xff;
            (key.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (self.hash_shift + 32)) as usize
        } else {
            (u64::from_be_bytes(word).wrapping_mul(0x1e35_a7bd) >> (self.hash_shift + 32)) as usize
        }
    }

    fn insert_range<const BYTES: usize, const STEP: usize>(
        &mut self,
        input: &[u8],
        range: std::ops::Range<usize>,
        base: u64,
    ) {
        let end = range.end.min(input.len().saturating_sub(BYTES - 1));
        if range.start >= end {
            return;
        }
        let start = base + range.start as u64;
        let first = self.prepare_range(start, base + end as u64);
        for (offset, bytes) in input[range.start..end + BYTES - 1]
            .array_windows::<BYTES>()
            .enumerate()
            .step_by(STEP)
        {
            let slot = (start as usize).wrapping_add(offset) & self.previous_mask;
            let hash = self.hash(bytes);
            self.insert_at(first + offset as u16, hash, slot);
        }
    }

    fn insert_run(&mut self, start: u64, end: u64, hash: usize) {
        let first = self.prepare_range(start, end);
        let count = (end - start) as usize;
        let slot = start as usize & self.previous_mask;
        // All of these prefixes contain the same repeated byte. Apart from the
        // first link into earlier history, each points one byte backwards.
        let previous = &mut self.previous[..=self.previous_mask];
        let first_chunk = count.min(previous.len() - slot);
        previous[slot..slot + first_chunk].fill(1);
        previous[..count - first_chunk].fill(1);
        previous[slot] = replace_head(&mut self.heads[hash], first);
        self.heads[hash] = first + (count - 1) as u16;
    }

    fn prepare_range(&mut self, start: u64, end: u64) -> u16 {
        if end - 1 - self.origin >= u64::from(u16::MAX) {
            self.rebase(start - WINDOW as u64);
        }
        (start - self.origin + 1) as u16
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
        let distance = replace_head(&mut self.heads[hash], current);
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

    fn find<const BYTES: usize>(
        &self,
        input: &[u8],
        position: usize,
        current: u64,
        distance: u16,
        mut best: usize,
    ) -> Option<Match> {
        let max_chain = if BYTES == 8 {
            TEXT_MAX_CHAIN
        } else {
            MAX_CHAIN
        };
        let mut distance = usize::from(distance);
        if distance > WINDOW {
            return None;
        }
        let limit = (input.len() - position).min(usize::from(MAX_MATCH));
        if best >= limit {
            return None;
        }
        let target = &input[position..position + limit];
        let target_word = target
            .first_chunk::<8>()
            .map(|bytes| u64::from_le_bytes(*bytes));
        let mut check_start = best.saturating_sub(3);
        let mut check_word = if BYTES == 8 {
            *target[check_start..].first_chunk::<4>()?
        } else {
            [0; 4]
        };
        let previous = &self.previous[..=self.previous_mask];
        let mut found = None;
        let mut remaining = max_chain;
        while remaining != 0 && distance <= WINDOW {
            remaining -= 1;
            let source = &input[position - distance..position - distance + limit];
            let can_extend = best < 8
                || if BYTES == 8 {
                    // This word ends at the first new byte and also rules
                    // out candidates that differ immediately before it.
                    *source[check_start..].first_chunk::<4>()? == check_word
                } else {
                    source[best] == target[best]
                };
            if can_extend {
                let length = if let Some(word) = target_word {
                    let mismatch = u64::from_le_bytes(*source.first_chunk::<8>()?) ^ word;
                    if mismatch != 0 {
                        mismatch.trailing_zeros() as usize / 8
                    } else {
                        match_length(source, target, 8)
                    }
                } else {
                    match_length(source, target, 0)
                };
                if length > best {
                    best = length;
                    found = Some(Match {
                        length: length as u16,
                        distance: distance as u16,
                    });
                    if length >= limit.min(NICE_LENGTH) {
                        break;
                    }
                    if BYTES == 8 {
                        check_start = length - 3;
                        check_word = *target[check_start..].first_chunk::<4>()?;
                    }
                    if length >= GOOD_LENGTH && distance < length {
                        remaining = remaining.min(max_chain / 4);
                    }
                }
            }
            let slot = (current as usize).wrapping_sub(distance) & self.previous_mask;
            distance += usize::from(previous[slot]);
        }
        found
    }
}

fn replace_head(head: &mut u16, current: u16) -> u16 {
    let previous = std::mem::replace(head, current);
    if previous == 0 {
        u16::MAX
    } else {
        current - previous
    }
}

fn match_length(source: &[u8], target: &[u8], matched: usize) -> usize {
    if matched == 0 {
        let (Some(left), Some(right)) = (source.first_chunk::<4>(), target.first_chunk::<4>())
        else {
            return 0;
        };
        let mismatch = u32::from_le_bytes(*left) ^ u32::from_le_bytes(*right);
        if mismatch != 0 {
            return mismatch.trailing_zeros() as usize / 8;
        }
    }
    let (source_words, _) = source[matched..].as_chunks::<8>();
    let (target_words, tail) = target[matched..].as_chunks::<8>();
    for (index, (left, right)) in source_words.iter().zip(target_words).enumerate() {
        let mismatch = u64::from_le_bytes(*left) ^ u64::from_le_bytes(*right);
        if mismatch != 0 {
            return matched + 8 * index + mismatch.trailing_zeros() as usize / 8;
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

fn is_text(input: &[u8]) -> bool {
    input
        .iter()
        .all(|&byte| !byte.is_ascii_control() || matches!(byte, b'\t' | b'\r' | b'\n'))
        && match std::str::from_utf8(input) {
            Ok(_) => true,
            // The fixed-size sample may end partway through a character.
            Err(error) => error.error_len().is_none(),
        }
}

fn find_period(input: &[u8]) -> Option<usize> {
    if input.len() < WINDOW {
        return None;
    }
    let prefix = input.first_chunk::<8>()?;
    let distance = input[1..MAX_PERIOD + 8]
        .array_windows::<8>()
        .position(|bytes| bytes == prefix)?
        + 1;
    // Verify the whole block once before emitting periodic back-references.
    (input[distance..] == input[..input.len() - distance]).then_some(distance)
}
