use super::super::WINDOW;

use super::{Frequencies, Token};

pub(super) const MAX_MATCH: u16 = 258;

const MAX_HASH_BITS: u32 = 15;
const LARGE_BINARY_HASH_BITS: u32 = 17;
const MAX_CHAIN: usize = 16;
const MAX_LAZY_LENGTH: u16 = 5;
const TEXT_MAX_CHAIN: usize = 32;
const TEXT_MAX_LAZY_LENGTH: u16 = 24;
const TEXT_SAMPLE: usize = 256;
const MAX_PERIOD: usize = 256;
const MAX_INSERT_LENGTH: u16 = 32;
const GOOD_LENGTH: usize = 192;

// Wider heads avoid sweeping the table every 32 KiB in WebAssembly.
// The search still uses 16-bit backward links and the same 32 KiB window.
#[cfg(target_arch = "wasm32")]
type Head = u32;
#[cfg(not(target_arch = "wasm32"))]
type Head = u16;

#[derive(Clone, Copy)]
struct Match {
    length: u16,
    distance: u16,
}

#[derive(Default)]
pub(super) struct MatchFinder {
    // Heads are positions relative to origin, plus `bias + 1`. Links are backward
    // distances, so they stay valid when the heads are rebased. Advancing `bias`
    // past `max_head + WINDOW` invalidates stale heads from earlier streams without
    // zeroing the entire hash table between small/medium streams.
    heads: Vec<Head>,
    previous: Vec<u16>,
    previous_mask: usize,
    origin: u64,
    bias: Head,
    max_head: Head,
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
        let table_len = 1usize << hash_bits;
        let next_bias = u64::from(self.max_head) + WINDOW as u64 + 1;
        if self.heads.len() == table_len
            && next_bias
                .saturating_add(input.len() as u64)
                .saturating_add(2)
                < u64::from(Head::MAX)
        {
            self.bias = next_bias as Head;
        } else {
            self.heads.clear();
            self.heads.resize(table_len, 0);
            self.bias = 0;
            self.max_head = 0;
        }
        if self.previous.len() < history {
            self.previous.resize(history, 0);
        }
        self.previous_mask = history - 1;
        self.origin = 0;
        self.hash_shift = u64::BITS - hash_bits;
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
            let end = if seed == 0 { input.len() } else { start + seed };
            let relink = self.period.is_some();
            self.tokenize_regular(&input[..end], start, base, relink, tokens)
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
        relink: bool,
        tokens: &mut Vec<Token>,
    ) -> Frequencies {
        if self.text {
            self.tokenize_block::<8>(input, start, base, relink, tokens)
        } else {
            self.tokenize_block::<4>(input, start, base, relink, tokens)
        }
    }

    fn tokenize_block<const BYTES: usize>(
        &mut self,
        input: &[u8],
        start: usize,
        base: u64,
        relink: bool,
        tokens: &mut Vec<Token>,
    ) -> Frequencies {
        // For binary streams, try a lazy match only after a minimum-length
        // match. Longer matches already repay the cost of emitting them.
        let (minimum, max_lazy) = if BYTES == 8 {
            (7, TEXT_MAX_LAZY_LENGTH)
        } else {
            (4, MAX_LAZY_LENGTH)
        };
        let max_chain = chain_limit(BYTES);
        tokens.clear();
        let mut stats = Frequencies::new();

        // Reinsert the history positions whose lookahead crossed the block
        // edge. Periodic blocks left the dictionary untouched: relink all of
        // the retained history before using it again.
        let history = if relink {
            self.origin = base;
            self.bias = 0;
            self.max_head = 0;
            self.heads.fill(0);
            0
        } else {
            start.saturating_sub(BYTES - 1)
        };
        self.insert_range::<BYTES, 1>(input, history..start, base);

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
        let word = u64::from_be_bytes(word);
        // Read eight text bytes at once, but key on seven so a seven-byte
        // match still reaches its chain.
        let (key, multiplier) = if BYTES == 8 {
            (word & !0xff, 0x9e37_79b9_7f4a_7c15)
        } else {
            (word, 0x1e35_a7bd)
        };
        (key.wrapping_mul(multiplier) >> self.hash_shift) as usize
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
            self.insert_at(first + offset as Head, hash, slot);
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
        self.heads[hash] = first + (count - 1) as Head;
    }

    /// Rebases the heads when `start..end` would not fit them and returns
    /// the head value of `start`.
    #[inline]
    fn prepare_range(&mut self, start: u64, end: u64) -> Head {
        if u64::from(self.bias) + (end - 1 - self.origin) >= u64::from(Head::MAX) {
            self.rebase(start.saturating_sub(WINDOW as u64).max(self.origin));
        }
        let first = (u64::from(self.bias) + (start - self.origin) + 1) as Head;
        let last = (u64::from(self.bias) + (end - 1 - self.origin) + 1) as Head;
        if last > self.max_head {
            self.max_head = last;
        }
        first
    }

    #[inline]
    fn insert(&mut self, position: u64, hash: usize) -> u16 {
        let current = self.prepare_range(position, position + 1);
        let slot = position as usize & self.previous_mask;
        self.insert_at(current, hash, slot)
    }

    #[inline]
    fn insert_at(&mut self, current: Head, hash: usize, slot: usize) -> u16 {
        let distance = replace_head(&mut self.heads[hash], current);
        self.previous[slot] = distance;
        distance
    }

    fn distance(&self, position: u64, hash: usize) -> u16 {
        let head = self.heads[hash];
        if head == 0 {
            u16::MAX
        } else {
            let current = u64::from(self.bias) + (position - self.origin) + 1;
            u16::try_from(current.saturating_sub(u64::from(head))).unwrap_or(u16::MAX)
        }
    }

    #[cold]
    fn rebase(&mut self, origin: u64) {
        let shift =
            (u64::from(self.bias) + (origin - self.origin)).min(u64::from(Head::MAX)) as Head;
        for head in &mut self.heads {
            *head = head.saturating_sub(shift);
        }
        self.origin = origin;
        self.bias = 0;
        self.max_head = self.max_head.saturating_sub(shift);
    }

    #[inline(always)]
    fn find<const BYTES: usize>(
        &self,
        input: &[u8],
        position: usize,
        current: u64,
        distance: u16,
        mut best: usize,
    ) -> Option<Match> {
        let max_chain = chain_limit(BYTES);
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
        let mut check_word = *target[check_start..].first_chunk::<4>()?;
        let previous = &self.previous[..=self.previous_mask];
        let mut found = None;
        let mut remaining = max_chain;
        while remaining != 0 && distance <= WINDOW {
            remaining -= 1;
            let source_start = position - distance;
            // A longer match must include these four bytes, ending at the
            // first byte past the current best match.
            let can_extend = *input[source_start + check_start..].first_chunk::<4>()? == check_word;
            if can_extend {
                let source = &input[source_start..source_start + limit];
                let length = if let Some(word) = target_word {
                    let mismatch = u64::from_le_bytes(*source.first_chunk::<8>()?) ^ word;
                    if mismatch != 0 {
                        mismatch.trailing_zeros() as usize / 8
                    } else {
                        match_length(source, target)
                    }
                } else {
                    // Fewer than eight bytes remain at the end of the input.
                    source
                        .iter()
                        .zip(target)
                        .take_while(|(left, right)| left == right)
                        .count()
                };
                if length > best {
                    best = length;
                    found = Some(Match {
                        length: length as u16,
                        distance: distance as u16,
                    });
                    if length == limit {
                        break;
                    }
                    check_start = length - 3;
                    check_word = *target[check_start..].first_chunk::<4>()?;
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

fn replace_head(head: &mut Head, current: Head) -> u16 {
    let previous = std::mem::replace(head, current);
    if previous == 0 {
        u16::MAX
    } else {
        u16::try_from(u64::from(current - previous)).unwrap_or(u16::MAX)
    }
}

const fn chain_limit(key_bytes: usize) -> usize {
    if key_bytes == 8 {
        TEXT_MAX_CHAIN
    } else {
        MAX_CHAIN
    }
}

/// Extends a match whose first eight bytes are equal. Both slices have the
/// same length.
fn match_length(source: &[u8], target: &[u8]) -> usize {
    let (source_words, _) = source[8..].as_chunks::<8>();
    let (target_words, tail) = target[8..].as_chunks::<8>();
    for (index, (left, right)) in source_words.iter().zip(target_words).enumerate() {
        let mismatch = u64::from_le_bytes(*left) ^ u64::from_le_bytes(*right);
        if mismatch != 0 {
            return 8 + 8 * index + mismatch.trailing_zeros() as usize / 8;
        }
    }
    // Read a full word at the end, overlapping bytes already compared.
    if !tail.is_empty()
        && let (Some(left), Some(right)) = (source.last_chunk::<8>(), target.last_chunk::<8>())
    {
        let mismatch = u64::from_le_bytes(*left) ^ u64::from_le_bytes(*right);
        return target.len() - 8 + mismatch.trailing_zeros() as usize / 8;
    }
    target.len()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebasing_preserves_the_window_at_the_head_limit() {
        let mut finder = MatchFinder::default();
        finder.reset(&[0; 16]);
        let boundary = u64::from(Head::MAX);
        let old = boundary - WINDOW as u64 - 1;
        let retained = old + 1;

        assert_eq!(finder.insert(old, 0), u16::MAX);
        assert_eq!(finder.insert(retained, 1), u16::MAX);
        assert_eq!(finder.insert(boundary - 1, 2), u16::MAX);
        assert_eq!(finder.insert(boundary, 2), 1);
        assert_eq!(finder.distance(boundary, 0), u16::MAX);
        assert_eq!(finder.distance(boundary, 1), WINDOW as u16);
    }

    #[test]
    fn a_distant_head_does_not_wrap_to_a_short_link() {
        let distance = u64::from(u16::MAX) + 2;
        let mut finder = MatchFinder::default();
        finder.reset(&[0; 16]);
        assert_eq!(finder.insert(0, 0), u16::MAX);
        assert_eq!(finder.distance(distance, 0), u16::MAX);
        assert_eq!(finder.insert(distance, 0), u16::MAX);
    }

    #[test]
    fn repeated_resets_match_fresh_finder_output() {
        let streams = [
            b"BT /F1 10 Tf 1 0 0 1 72 720 Tm (Hello world! Hello world!) Tj ET\n".repeat(40),
            b"q 1 0 0 1 40 700 cm 0 0 500 18 re f Q BT /F1 9 Tf (Invoice #1042) Tj ET\n".repeat(50),
            b"BT /F1 10 Tf 1 0 0 1 72 720 Tm (Hello world! Hello world!) Tj ET\n".repeat(40),
            (0..2048u32)
                .map(|i| (i.wrapping_mul(37) ^ (i >> 3)) as u8)
                .collect::<Vec<_>>(),
        ];
        let mut reused = MatchFinder::default();
        let mut reused_tokens = Vec::new();
        for stream in &streams {
            reused.reset(stream);
            reused.tokenize(stream, 0, 0, &mut reused_tokens);

            let mut fresh = MatchFinder::default();
            let mut fresh_tokens = Vec::new();
            fresh.reset(stream);
            fresh.tokenize(stream, 0, 0, &mut fresh_tokens);

            assert_eq!(reused_tokens.len(), fresh_tokens.len());
            for (a, b) in reused_tokens.iter().zip(&fresh_tokens) {
                assert_eq!(a.0, b.0);
            }
        }
    }
}
