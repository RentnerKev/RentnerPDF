//! VP8's probability-weighted binary range decoder (RFC 6386 §7).

pub(super) struct BoolDecoder<'a> {
    remaining: &'a [u8],
    range: u32,
    value: u32,
    shift: u32,
    padding: u8,
}

impl<'a> BoolDecoder<'a> {
    pub(super) fn new(data: &'a [u8]) -> Self {
        let first = data.first().copied().unwrap_or(0);
        let second = data.get(1).copied().unwrap_or(0);
        Self {
            remaining: data.get(2..).unwrap_or_default(),
            range: 255,
            value: u32::from(u16::from_be_bytes([first, second])),
            shift: 0,
            padding: 2 - data.len().min(2) as u8,
        }
    }

    pub(super) fn bit(&mut self, probability: u8) -> bool {
        let split = 1 + (((self.range - 1) * u32::from(probability)) >> 8);
        let pivot = split << 8;
        let bit = self.value >= pivot;
        if bit {
            self.range -= split;
            self.value -= pivot;
        } else {
            self.range = split;
        }

        let shift = self.range.leading_zeros() - 24;
        self.range <<= shift;
        self.value <<= shift;
        self.shift += shift;
        if self.shift >= 8 {
            self.shift -= 8;
            if let Some((&byte, rest)) = self.remaining.split_first() {
                self.value |= u32::from(byte) << self.shift;
                self.remaining = rest;
            } else {
                // A zero lookahead byte can finish a partition. More means
                // the stream ran out before providing the coded decisions.
                self.padding = self.padding.saturating_add(1);
            }
        }
        bit
    }

    pub(super) fn flag(&mut self) -> bool {
        self.bit(128)
    }

    pub(super) fn literal(&mut self, width: u8) -> u8 {
        (0..width).fold(0, |value, _| (value << 1) | u8::from(self.flag()))
    }

    pub(super) fn optional_signed(&mut self, width: u8) -> i32 {
        if !self.flag() {
            return 0;
        }
        let value = i32::from(self.literal(width));
        if self.flag() {
            -value
        } else {
            value
        }
    }

    pub(super) fn symbol(&mut self, tree: &[i8], probabilities: &[u8], mut node: usize) -> usize {
        loop {
            let child = tree[node + usize::from(self.bit(probabilities[node / 2]))];
            if child <= 0 {
                return usize::from(child.unsigned_abs());
            }
            node = child as usize;
        }
    }

    pub(super) fn truncated(&self) -> bool {
        self.padding > 1
    }
}
