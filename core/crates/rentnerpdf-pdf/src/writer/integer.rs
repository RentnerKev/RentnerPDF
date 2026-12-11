#[cfg(test)]
mod tests;

const DIGIT_PAIRS: [[u8; 2]; 100] = {
    let mut pairs = [[0; 2]; 100];
    let mut value = 0;
    while value < pairs.len() {
        pairs[value] = [b'0' + (value / 10) as u8, b'0' + (value % 10) as u8];
        value += 1;
    }
    pairs
};

#[derive(Default)]
pub(crate) struct IntegerBuffer {
    // u64::MAX and i64::MIN both need at most 20 bytes, including any sign.
    bytes: [u8; 20],
}

impl IntegerBuffer {
    #[inline]
    pub(crate) fn format_signed(&mut self, value: impl Into<i64>) -> &[u8] {
        let value = value.into();
        let mut start = self.write_digits(value.unsigned_abs());
        if value < 0 {
            start -= 1;
            self.bytes[start] = b'-';
        }
        &self.bytes[start..]
    }

    #[inline]
    pub(crate) fn format_unsigned(&mut self, value: impl Into<u64>) -> &[u8] {
        let start = self.write_digits(value.into());
        &self.bytes[start..]
    }

    #[inline]
    fn write_digits(&mut self, mut value: u64) -> usize {
        // Fill from the right so each trailing group keeps its leading zeros.
        let mut start = self.bytes.len();
        while value >= 10_000 {
            let group = (value % 10_000) as usize;
            let [thousands, hundreds] = DIGIT_PAIRS[group / 100];
            let [tens, ones] = DIGIT_PAIRS[group % 100];
            start -= 4;
            self.bytes[start..start + 4].copy_from_slice(&[thousands, hundreds, tens, ones]);
            value /= 10_000;
        }

        let mut value = value as usize;
        if value >= 100 {
            let pair = DIGIT_PAIRS[value % 100];
            start -= 2;
            self.bytes[start..start + 2].copy_from_slice(&pair);
            value /= 100;
        }

        let [tens, ones] = DIGIT_PAIRS[value];
        start -= 1;
        self.bytes[start] = ones;
        if value >= 10 {
            start -= 1;
            self.bytes[start] = tens;
        }
        start
    }
}
