//! The MQ arithmetic decoder shared by JBIG2 (ITU-T T.88, Annex E) and JPEG 2000
//! (ISO/IEC 15444-1, Annex C), with its probability estimation table.
//!
//! INITDEC, BYTEIN and DECODE follow the software conventions variant of T.88 Annex G.
//! Adapted from `hayro-jbig2` and `hayro-jpeg2000`, which carry the same decoder.

/// Decodes bits from MQ-coded data, one context label per bit.
pub(crate) struct ArithmeticDecoder<'a> {
    /// The coded data.
    data: &'a [u8],
    /// The C register (T.88 Table E.1).
    c: u32,
    /// The A register (T.88 Table E.1).
    a: u32,
    /// The position of the current byte, at most the length of the data.
    base_pointer: usize,
    /// The bits left in the current byte (CT).
    shift_count: u32,
    /// How often BYTEIN met the end-of-data marker.
    markers_seen: u32,
    /// The decisions callers counted after the decoder met the end-of-data marker.
    decisions_past_end: u64,
}

// Encoders may trim trailing 0xFF 0x7F pairs, so valid data can hit the end marker many times.
const MAX_MARKERS: u32 = 65_536;

// Past the end-of-data marker the decoder reads 1 bits, and a context at Qe = 0x0001 decodes
// up to 32,768 decisions per bit without reading another, about 2^18 per marker: the markers
// alone allow 2^34 decisions. A trimmed tail is a run of more probable symbols, such as the
// white bottom of a page; 2^26 decisions cover a white A4 page at 600 dpi.
const MAX_DECISIONS_PAST_END: u64 = 1 << 26;

impl<'a> ArithmeticDecoder<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        let mut decoder = ArithmeticDecoder {
            data,
            c: 0,
            a: 0,
            base_pointer: 0,
            shift_count: 0,
            markers_seen: 0,
            decisions_past_end: 0,
        };

        decoder.initialize();

        decoder
    }

    /// Whether the decoder has read past the end of its data for long enough that the rest
    /// of a region can only be garbage.
    #[inline(always)]
    pub(crate) fn is_exhausted(&self) -> bool {
        self.markers_seen > MAX_MARKERS || self.decisions_past_end > MAX_DECISIONS_PAST_END
    }

    /// Counts `decisions` that a caller decodes in bulk, such as a row of pixels, toward the
    /// work past the end of the data that [`Self::is_exhausted`] bounds.
    #[inline(always)]
    pub(crate) fn count_decisions(&mut self, decisions: u32) {
        if self.markers_seen != 0 {
            self.decisions_past_end = self.decisions_past_end.saturating_add(decisions.into());
        }
    }

    /// Decodes the next bit with `context`.
    #[inline(always)]
    pub(crate) fn read_bit(&mut self, context: &mut ArithmeticDecoderContext) -> u32 {
        self.decode(context)
    }

    // INITDEC.
    fn initialize(&mut self) {
        self.c = ((self.current_byte() as u32) ^ 0xff) << 16;
        self.read_byte();

        self.c <<= 7;
        self.shift_count -= 7;
        self.a = 0x8000;
    }

    // BYTEIN.
    #[inline(always)]
    fn read_byte(&mut self) {
        if self.current_byte() == 0xff {
            let b1 = self.next_byte();

            if b1 > 0x8f {
                self.shift_count = 8;
                self.markers_seen = self.markers_seen.saturating_add(1);
            } else {
                self.base_pointer += 1;
                self.c = self
                    .c
                    .wrapping_add(0xfe00)
                    .wrapping_sub((self.current_byte() as u32) << 9);
                self.shift_count = 7;
            }
        } else {
            self.base_pointer += 1;
            self.c = self
                .c
                .wrapping_add(0xff00)
                .wrapping_sub((self.current_byte() as u32) << 8);
            self.shift_count = 8;
        }
    }

    // RENORMD, shifting as many bits at once as the buffered byte allows.
    #[inline(always)]
    fn renormalize(&mut self) {
        while self.a & 0x8000 == 0 {
            if self.shift_count == 0 {
                self.read_byte();
            }

            let shifts_needed = self.a.leading_zeros() - 16;
            let batch = shifts_needed.min(self.shift_count);
            self.a <<= batch;
            self.c <<= batch;
            self.shift_count -= batch;
        }
    }

    // DECODE, with the MPS and LPS exchanges written without branches: an LPS swaps the
    // roles of `cond` in MPS_EXCHANGE, so both are XOR-ed with `is_lps`.
    #[inline(always)]
    pub(crate) fn decode(&mut self, context: &mut ArithmeticDecoderContext) -> u32 {
        let qe_entry = &QE_TABLE[context.index() as usize];

        self.a -= qe_entry.qe;

        if (self.c >> 16) < self.a && self.a & 0x8000 != 0 {
            return context.mps();
        }

        let is_lps = ((self.c >> 16) >= self.a) as u32;

        let lps_mask = is_lps.wrapping_neg();
        self.c -= (self.a << 16) & lps_mask;

        let cond = (self.a < qe_entry.qe) as u32;

        self.a = (self.a & !lps_mask) | (qe_entry.qe & lps_mask);

        let d = context.mps() ^ cond ^ is_lps;

        context.xor_mps((cond ^ is_lps) & (qe_entry.switch as u32));

        let pick_nlps = ((cond ^ is_lps) as u8).wrapping_neg();
        context.set_index(qe_entry.nmps ^ ((qe_entry.nmps ^ qe_entry.nlps) & pick_nlps));

        self.renormalize();

        d
    }

    // Decodes `count` MPS at once if none would renormalize; otherwise decodes nothing and returns false.
    #[inline(always)]
    pub(crate) fn decode_mps_run(&mut self, context: ArithmeticDecoderContext, count: u32) -> bool {
        let total_qe = QE_TABLE[context.index() as usize].qe * count;
        let floor = ((self.c >> 16) + 1).max(0x8000);

        if self.a >= floor + total_qe {
            self.a -= total_qe;
            true
        } else {
            false
        }
    }

    // Past the end of the data, the decoder reads 0xFF bytes; JPEG 2000 requires this for
    // code-blocks whose coding passes end before all their symbols are decoded.
    #[inline(always)]
    fn current_byte(&self) -> u8 {
        self.data.get(self.base_pointer).copied().unwrap_or(0xFF)
    }

    #[inline(always)]
    fn next_byte(&self) -> u8 {
        self.data
            .get(self.base_pointer + 1)
            .copied()
            .unwrap_or(0xFF)
    }
}

/// The state of a context: the index into the probability table in the low seven bits and
/// the more probable symbol in the high bit.
#[derive(Copy, Clone, Debug, Default)]
pub(crate) struct ArithmeticDecoderContext(u8);

impl ArithmeticDecoderContext {
    #[inline(always)]
    pub(crate) fn index(self) -> u32 {
        (self.0 & 0x7F) as u32
    }

    #[inline(always)]
    pub(crate) fn mps(self) -> u32 {
        (self.0 >> 7) as u32
    }

    #[inline(always)]
    fn set_index(&mut self, index: u8) {
        self.0 = (self.0 & 0x80) | index;
    }

    #[inline(always)]
    fn xor_mps(&mut self, val: u32) {
        self.0 ^= ((val & 1) << 7) as u8;
    }

    /// Resets the context to index 0 with MPS 0.
    #[inline(always)]
    pub(crate) fn reset(&mut self) {
        self.0 = 0;
    }

    /// Resets the context to `index` with MPS 0.
    #[inline(always)]
    pub(crate) fn reset_with_index(&mut self, index: u8) {
        self.0 = index;
    }
}

#[derive(Debug, Clone, Copy)]
struct QeData {
    qe: u32,
    nmps: u8,
    nlps: u8,
    switch: bool,
}

macro_rules! qe {
    ($($qe:expr, $nmps:expr, $nlps:expr, $switch:expr),+ $(,)?) => {
        [
            $(
                QeData {
                    qe: $qe,
                    nmps: $nmps,
                    nlps: $nlps,
                    switch: $switch,
                }
            ),+
        ]
    };
}

// Table E.1: Qe, NMPS, NLPS and SWITCH per index.
#[rustfmt::skip]
static QE_TABLE: [QeData; 47] = qe!(
    0x5601, 1, 1, true,
    0x3401, 2, 6, false,
    0x1801, 3, 9, false,
    0x0AC1, 4, 12, false,
    0x0521, 5, 29, false,
    0x0221, 38, 33, false,
    0x5601, 7, 6, true,
    0x5401, 8, 14, false,
    0x4801, 9, 14, false,
    0x3801, 10, 14, false,
    0x3001, 11, 17, false,
    0x2401, 12, 18, false,
    0x1C01, 13, 20, false,
    0x1601, 29, 21, false,
    0x5601, 15, 14, true,
    0x5401, 16, 14, false,
    0x5101, 17, 15, false,
    0x4801, 18, 16, false,
    0x3801, 19, 17, false,
    0x3401, 20, 18, false,
    0x3001, 21, 19, false,
    0x2801, 22, 19, false,
    0x2401, 23, 20, false,
    0x2201, 24, 21, false,
    0x1C01, 25, 22, false,
    0x1801, 26, 23, false,
    0x1601, 27, 24, false,
    0x1401, 28, 25, false,
    0x1201, 29, 26, false,
    0x1101, 30, 27, false,
    0x0AC1, 31, 28, false,
    0x09C1, 32, 29, false,
    0x08A1, 33, 30, false,
    0x0521, 34, 31, false,
    0x0441, 35, 32, false,
    0x02A1, 36, 33, false,
    0x0221, 37, 34, false,
    0x0141, 38, 35, false,
    0x0111, 39, 36, false,
    0x0085, 40, 37, false,
    0x0049, 41, 38, false,
    0x0025, 42, 39, false,
    0x0015, 43, 40, false,
    0x0009, 44, 41, false,
    0x0005, 45, 42, false,
    0x0001, 45, 43, false,
    0x5601, 46, 46, false,
);

#[cfg(test)]
pub(crate) mod encoder;

#[cfg(test)]
mod tests;
