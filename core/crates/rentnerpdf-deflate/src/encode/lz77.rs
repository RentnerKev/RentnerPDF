use crate::WINDOW;

pub(super) const MIN_MATCH: u16 = 3;
pub(super) const MAX_MATCH: u16 = 258;

const MAX_HASH_BITS: u32 = 15;
const MAX_CHAIN: usize = 48;
const MAX_LAZY_LENGTH: u16 = 32;
const MAX_SHORT_DISTANCE: usize = 4096;
const NO_POSITION: u64 = u64::MAX;

#[derive(Clone, Copy)]
pub(super) enum Token {
    Literal(u8),
    Match { length: u16, distance: u16 },
}

#[derive(Clone, Copy)]
struct Match {
    length: u16,
    distance: u16,
}

pub(super) struct MatchFinder {
    heads: Vec<u64>,
    previous: Vec<u64>,
    hash_shift: u32,
}

impl MatchFinder {
    pub(super) fn new(input_len: usize) -> Self {
        let history = input_len.min(WINDOW).next_power_of_two();
        let hash_bits = history.trailing_zeros().clamp(4, MAX_HASH_BITS);
        Self {
            heads: vec![NO_POSITION; 1 << hash_bits],
            previous: vec![NO_POSITION; history],
            hash_shift: u32::BITS - hash_bits,
        }
    }

    pub(super) fn tokenize(
        &mut self,
        input: &[u8],
        start: usize,
        base: u64,
        tokens: &mut Vec<Token>,
    ) {
        tokens.clear();

        // The last two history positions now have enough lookahead for a hash.
        for position in start.saturating_sub(2)..start {
            self.insert(input, position, base);
        }

        let mut position = start;
        let mut pending = None;
        while position < input.len() {
            let found = pending.take().or_else(|| self.find(input, position, base));
            self.insert(input, position, base);
            if let Some(found) = found {
                if found.length < MAX_LAZY_LENGTH
                    && let Some(next) = self.find(input, position + 1, base)
                    && next.length > found.length
                {
                    tokens.push(Token::Literal(input[position]));
                    pending = Some(next);
                    position += 1;
                    continue;
                }

                tokens.push(Token::Match {
                    length: found.length,
                    distance: found.distance,
                });
                let next_position = position + usize::from(found.length);
                for position in position + 1..next_position {
                    self.insert(input, position, base);
                }
                position = next_position;
            } else {
                tokens.push(Token::Literal(input[position]));
                position += 1;
            }
        }
    }

    fn hash(&self, input: &[u8], position: usize) -> Option<usize> {
        let [first, second, third] = input.get(position..position + 3)? else {
            return None;
        };
        let word = u32::from_be_bytes([0, *first, *second, *third]);
        Some((word.wrapping_mul(0x1e35_a7bd) >> self.hash_shift) as usize)
    }

    fn insert(&mut self, input: &[u8], position: usize, base: u64) {
        if let Some(hash) = self.hash(input, position) {
            let position = base + position as u64;
            let slot = position as usize & (self.previous.len() - 1);
            self.previous[slot] = self.heads[hash];
            self.heads[hash] = position;
        }
    }

    fn find(&self, input: &[u8], position: usize, base: u64) -> Option<Match> {
        let limit = (input.len() - position).min(usize::from(MAX_MATCH));
        let minimum = usize::from(MIN_MATCH);
        if limit < minimum {
            return None;
        }
        let current = base + position as u64;
        let mut candidate = self.heads[self.hash(input, position)?];
        let earliest = current.saturating_sub(WINDOW as u64);
        let target = &input[position..position + limit];
        let mut best = minimum - 1;
        let mut found = None;
        for _ in 0..MAX_CHAIN {
            if candidate == NO_POSITION || candidate < earliest {
                break;
            }
            let distance = (current - candidate) as usize;
            let source = &input[position - distance..position - distance + limit];
            // Hash collisions still need a prefix check. The next byte beyond
            // the best result rules out candidates that cannot beat it.
            if source[best] == target[best] && source[..minimum] == target[..minimum] {
                let mut length = minimum;
                while length + 8 <= limit
                    && source[length..length + 8] == target[length..length + 8]
                {
                    length += 8;
                }
                while length < limit && source[length] == target[length] {
                    length += 1;
                }
                if length > best && (length > minimum || distance <= MAX_SHORT_DISTANCE) {
                    best = length;
                    found = Some(Match {
                        length: length as u16,
                        distance: distance as u16,
                    });
                    if length == limit {
                        break;
                    }
                }
            }
            candidate = self.previous[candidate as usize & (self.previous.len() - 1)];
        }
        found
    }
}
