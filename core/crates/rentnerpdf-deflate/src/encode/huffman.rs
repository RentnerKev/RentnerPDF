use std::{cmp::Reverse, collections::BinaryHeap};

use crate::CODE_LENGTH_ORDER;

use super::{Bits, DISTANCE_COUNT, END_OF_BLOCK, Frequencies, LITERAL_COUNT};

const MAX_CODE_BITS: u8 = 15;
const MAX_HEADER_CODE_BITS: u8 = 7;

#[derive(Clone, Copy)]
pub(super) struct Code {
    pub(super) bits: u16,
    pub(super) width: u8,
}

pub(super) const FIXED_LITERALS: [Code; 288] = {
    let mut lengths = [8; 288];
    let mut symbol = 144;
    while symbol < 256 {
        lengths[symbol] = 9;
        symbol += 1;
    }
    while symbol < 280 {
        lengths[symbol] = 7;
        symbol += 1;
    }
    codes(&lengths)
};

pub(super) const FIXED_DISTANCES: [Code; 32] = codes(&[5; 32]);

pub(super) struct Dynamic {
    pub(super) literals: [Code; LITERAL_COUNT],
    pub(super) distances: [Code; DISTANCE_COUNT],
    pub(super) cost: usize,
    literal_count: usize,
    distance_count: usize,
    header_codes: [Code; CODE_LENGTH_ORDER.len()],
    header_code_count: usize,
    header_runs: Vec<Run>,
}

impl Dynamic {
    pub(super) fn new(stats: &Frequencies) -> Self {
        let literals = lengths(&stats.literals, MAX_CODE_BITS);
        let mut distances = lengths(&stats.distances, MAX_CODE_BITS);
        // Give literal-only blocks a one-bit distance code.
        if distances.iter().all(|&width| width == 0) {
            distances[0] = 1;
        }
        let literal_count = used(&literals);
        let distance_count = used(&distances);
        let runs = run_lengths(
            literals[..literal_count]
                .iter()
                .chain(&distances[..distance_count])
                .copied(),
        );

        let mut run_frequencies = [0; CODE_LENGTH_ORDER.len()];
        for run in &runs {
            run_frequencies[usize::from(run.symbol)] += 1;
        }
        // The header alphabet must have a complete tree even if all runs
        // use the same symbol. Pick a dummy from the start of the order.
        if run_frequencies.iter().filter(|&&count| count != 0).count() == 1 {
            let dummy = if run_frequencies[16] == 0 { 16 } else { 17 };
            run_frequencies[dummy] = 1;
        }
        let header_lengths = lengths(&run_frequencies, MAX_HEADER_CODE_BITS);
        let header_code_count =
            used(&CODE_LENGTH_ORDER.map(|symbol| header_lengths[symbol])).max(4);
        let header_codes = codes(&header_lengths);

        let literals = codes(&literals);
        let distances = codes(&distances);
        let run_cost = runs
            .iter()
            .map(|run| usize::from(header_codes[usize::from(run.symbol)].width + run.width))
            .sum::<usize>();
        let cost = stats.coded_cost(&literals, &distances) + 14 + 3 * header_code_count + run_cost;

        Self {
            literals,
            distances,
            cost,
            literal_count,
            distance_count,
            header_codes,
            header_code_count,
            header_runs: runs,
        }
    }

    pub(super) fn write_header(&self, bits: &mut Bits) {
        bits.write((self.literal_count - END_OF_BLOCK - 1) as u16, 5);
        bits.write((self.distance_count - 1) as u16, 5);
        bits.write((self.header_code_count - 4) as u16, 4);
        for &symbol in &CODE_LENGTH_ORDER[..self.header_code_count] {
            bits.write(u16::from(self.header_codes[symbol].width), 3);
        }
        for run in &self.header_runs {
            bits.code(self.header_codes[usize::from(run.symbol)]);
            bits.write(u16::from(run.extra), run.width);
        }
    }
}

fn used(lengths: &[u8]) -> usize {
    lengths
        .iter()
        .rposition(|&width| width != 0)
        .map_or(0, |index| index + 1)
}

const fn codes<const N: usize>(lengths: &[u8; N]) -> [Code; N] {
    let mut counts = [0; MAX_CODE_BITS as usize + 1];
    let mut symbol = 0;
    while symbol < N {
        counts[lengths[symbol] as usize] += 1;
        symbol += 1;
    }
    counts[0] = 0;

    // Canonical codes sort first by width and then by symbol.
    let mut next = [0_u16; MAX_CODE_BITS as usize + 1];
    let mut width = 1;
    while width < next.len() {
        next[width] = (next[width - 1] + counts[width - 1]) << 1;
        width += 1;
    }
    let mut output = [Code { bits: 0, width: 0 }; N];
    let mut symbol = 0;
    while symbol < N {
        let width = lengths[symbol];
        if width != 0 {
            let code = &mut next[width as usize];
            // Huffman codes go most significant bit first into the
            // little-endian bit stream.
            output[symbol] = Code {
                bits: code.reverse_bits() >> (16 - width),
                width,
            };
            *code += 1;
        }
        symbol += 1;
    }
    output
}

fn lengths<const N: usize>(frequencies: &[u32; N], limit: u8) -> [u8; N] {
    let mut parents = Vec::with_capacity(2 * N - 1);
    let mut tree = BinaryHeap::with_capacity(N);
    let mut minimum = 1;
    loop {
        parents.clear();
        parents.resize(N, 0);
        tree.clear();
        for (symbol, &frequency) in frequencies.iter().enumerate() {
            if frequency != 0 {
                tree.push(Reverse((frequency.max(minimum), symbol)));
            }
        }

        // Order equal weights by node index for deterministic code lengths.
        while let (Some(Reverse((left_weight, left))), Some(Reverse((right_weight, right)))) =
            (tree.pop(), tree.pop())
        {
            let parent = parents.len();
            parents[left] = parent;
            parents[right] = parent;
            parents.push(0);
            tree.push(Reverse((left_weight + right_weight, parent)));
        }

        // Walk from root to leaves, replacing parent indices with depths.
        for node in (0..parents.len()).rev() {
            let parent = parents[node];
            parents[node] = if parent == 0 { 0 } else { parents[parent] + 1 };
        }
        if parents[..N]
            .iter()
            .all(|&depth| depth <= usize::from(limit))
        {
            return std::array::from_fn(|symbol| {
                if frequencies[symbol] == 0 {
                    0
                } else {
                    parents[symbol].max(1) as u8
                }
            });
        }
        // Raising the frequency floor shortens the deepest codes. It
        // eventually balances the tree if the block's weights are skewed.
        minimum *= 2;
    }
}

struct Run {
    symbol: u8,
    extra: u8,
    width: u8,
}

fn run_lengths(lengths: impl Iterator<Item = u8>) -> Vec<Run> {
    let mut lengths = lengths.peekable();
    let mut runs = Vec::new();
    while let Some(length) = lengths.next() {
        let mut count = 1;
        while lengths.next_if_eq(&length).is_some() {
            count += 1;
        }

        if length != 0 {
            runs.push(Run {
                symbol: length,
                extra: 0,
                width: 0,
            });
            count -= 1;
        }
        while count != 0 {
            let (symbol, min, max, width) = match (length, count) {
                (0, 11..) => (18, 11, 138, 7),
                (0, 3..) => (17, 3, 10, 3),
                (_, 3..) => (16, 3, 6, 2),
                _ => (length, 1, 1, 0),
            };
            let repeat = count.min(max);
            runs.push(Run {
                symbol,
                extra: (repeat - min) as u8,
                width,
            });
            count -= repeat;
        }
    }
    runs
}
