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
    header_runs: Runs,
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
        for run in runs.as_slice() {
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
            .as_slice()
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
        bits.write((self.literal_count - END_OF_BLOCK - 1) as u32, 5);
        bits.write((self.distance_count - 1) as u32, 5);
        bits.write((self.header_code_count - 4) as u32, 4);
        for &symbol in &CODE_LENGTH_ORDER[..self.header_code_count] {
            bits.write(u32::from(self.header_codes[symbol].width), 3);
        }
        for run in self.header_runs.as_slice() {
            bits.code_with_extra(
                self.header_codes[usize::from(run.symbol)],
                u32::from(run.extra),
                run.width,
            );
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
    let mut nodes = [[(0_u32, 0_u16); N]; 2];
    let nodes = nodes.as_flattened_mut();
    let mut leaf_count = 0;
    for (symbol, &frequency) in frequencies.iter().enumerate() {
        if frequency != 0 {
            nodes[leaf_count] = (frequency, symbol as u16);
            leaf_count += 1;
        }
    }
    let mut output = [0; N];
    if leaf_count < 2 {
        if leaf_count == 1 {
            output[usize::from(nodes[0].1)] = 1;
        }
        return output;
    }
    nodes[..leaf_count].sort_unstable();
    let mut parents = [[0_u16; N]; 2];
    let parents = parents.as_flattened_mut();
    let mut leaf = 0;
    let mut branch = leaf_count;
    let root = 2 * leaf_count - 2;
    for parent in leaf_count..=root {
        // Merges produce branches in increasing weight order. Merge the two
        // queues in order, preferring leaves and older branches on ties.
        let mut next = || {
            let front =
                if leaf < leaf_count && (branch == parent || nodes[leaf].0 <= nodes[branch].0) {
                    &mut leaf
                } else {
                    &mut branch
                };
            let node = *front;
            *front += 1;
            parents[node] = parent as u16;
            nodes[node].0
        };
        nodes[parent].0 = next() + next();
    }

    // Walk from root to leaves, replacing parent indices with depths.
    for node in (0..root).rev() {
        parents[node] = parents[usize::from(parents[node])] + 1;
    }
    let mut counts = [0_usize; MAX_CODE_BITS as usize + 1];
    let limit = usize::from(limit);
    for (node, &(_, symbol)) in nodes[..leaf_count].iter().enumerate() {
        let depth = usize::from(parents[node]).min(limit);
        output[usize::from(symbol)] = depth as u8;
        counts[depth] += 1;
    }
    let used: usize = (1..=limit)
        .map(|width| counts[width] << (limit - width))
        .sum();
    if used == 1 << limit {
        return output;
    }
    limit_lengths(
        &nodes[..leaf_count],
        &mut counts[..=limit],
        used,
        &mut output,
    );
    output
}

fn limit_lengths(leaves: &[(u32, u16)], counts: &mut [usize], used: usize, output: &mut [u8]) {
    let limit = counts.len() - 1;
    // Truncation overfills the tree. Each step opens one slot at maximum
    // depth while preserving the number of leaves. Then give shorter codes
    // to the more frequent symbols.
    for _ in (1 << limit)..used {
        let mut width = limit - 1;
        while counts[width] == 0 {
            width -= 1;
        }
        counts[width] -= 1;
        counts[width + 1] += 2;
        counts[limit] -= 1;
    }
    let mut leaves = leaves.iter();
    for (width, &count) in counts.iter().enumerate().rev() {
        for &(_, symbol) in leaves.by_ref().take(count) {
            output[usize::from(symbol)] = width as u8;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Run {
    symbol: u8,
    extra: u8,
    width: u8,
}

struct Runs {
    entries: [Run; LITERAL_COUNT + DISTANCE_COUNT],
    len: usize,
}

impl Runs {
    fn push(&mut self, run: Run) {
        self.entries[self.len] = run;
        self.len += 1;
    }

    fn as_slice(&self) -> &[Run] {
        &self.entries[..self.len]
    }
}

fn run_lengths(lengths: impl Iterator<Item = u8>) -> Runs {
    let mut lengths = lengths.peekable();
    let mut runs = Runs {
        entries: [Run::default(); LITERAL_COUNT + DISTANCE_COUNT],
        len: 0,
    };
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

#[cfg(test)]
mod tests {
    use super::{MAX_CODE_BITS, MAX_HEADER_CODE_BITS, lengths};

    #[test]
    fn limits_skewed_lengths_to_a_complete_tree() {
        let mut frequencies = [1_u32; 22];
        for index in 2..frequencies.len() {
            frequencies[index] = frequencies[index - 1] + frequencies[index - 2];
        }

        for (frequencies, limit) in [
            (frequencies, MAX_CODE_BITS),
            (
                std::array::from_fn(|i| if i < 13 { frequencies[i] } else { 0 }),
                MAX_HEADER_CODE_BITS,
            ),
        ] {
            let widths = lengths(&frequencies, limit);
            let mut used = 0;
            for (&width, frequency) in widths.iter().zip(frequencies) {
                if frequency == 0 {
                    assert_eq!(width, 0);
                } else {
                    assert!((1..=limit).contains(&width));
                    used += 1 << (limit - width);
                }
            }
            assert_eq!(used, 1 << limit);
        }
    }
}
