use super::{Block, Cursor, Scan, ScanChannel, ScanKind, ZIGZAG};

pub(super) struct Bits<'a> {
    input: Cursor<'a>,
    buffer: u32,
    buffered: u8,
}

impl<'a> Bits<'a> {
    pub(super) fn new(input: Cursor<'a>) -> Self {
        Self {
            input,
            buffer: 0,
            buffered: 0,
        }
    }

    fn peek(&mut self, count: u8) -> Option<u16> {
        while self.buffered < count {
            let (&byte, mut rest) = self.input.0.split_first()?;
            if byte == 0xFF {
                // In entropy data an FF byte must be followed by a stuffed
                // zero. Leave scan and restart markers for the caller.
                rest = rest.strip_prefix(&[0])?;
            }
            self.input.0 = rest;
            self.buffer = (self.buffer << 8) | u32::from(byte);
            self.buffered += 8;
        }
        let mask = (1_u32 << count) - 1;
        Some(((self.buffer >> (self.buffered - count)) & mask) as u16)
    }

    fn read(&mut self, count: u8) -> Option<u16> {
        let value = self.peek(count)?;
        self.buffered -= count;
        Some(value)
    }

    fn signed(&mut self, count: u8) -> Option<i32> {
        if count == 0 {
            return Some(0);
        }
        let value = i32::from(self.read(count)?);
        if value < (1 << (count - 1)) {
            Some(value + 1 - (1 << count))
        } else {
            Some(value)
        }
    }

    pub(super) fn restart(&mut self, sequence: u8) -> Option<()> {
        self.align()?;
        if self.input.marker()? != 0xD0 + sequence {
            return None;
        }
        Some(())
    }

    pub(super) fn finish(mut self, repaired_size: bool) -> Option<Cursor<'a>> {
        if repaired_size {
            // A PDF may deliberately use fewer MCUs than are in the stream.
            // Find the next segment without decoding or allocating the tail.
            while let Some(at) = self.input.0.iter().position(|&byte| byte == 0xFF) {
                let marker = &self.input.0[at..];
                let mut after = Cursor(marker);
                let code = loop {
                    if let code @ 0..=0xFE = after.byte()? {
                        break code;
                    }
                };
                if matches!(code, 0 | 0xD0..=0xD7) {
                    self.input = after;
                } else {
                    return Some(Cursor(marker));
                }
            }
            Some(Cursor(&[]))
        } else {
            self.align()?;
            Some(self.input)
        }
    }

    fn align(&mut self) -> Option<()> {
        if self.buffered >= 8 {
            return None;
        }
        self.buffered = 0;
        self.buffer = 0;
        Some(())
    }
}

#[derive(Clone, Copy, Default)]
struct CodeRange {
    first: u32,
    count: u32,
    offset: usize,
}

pub(super) struct Huffman {
    prefix: [u16; 256],
    ranges: [CodeRange; 16],
    symbols: [u8; 256],
}

impl Huffman {
    pub(super) fn new(counts: &[u8; 16], symbols: &[u8]) -> Option<Self> {
        if symbols.is_empty() || symbols.len() > 256 {
            return None;
        }
        let mut table = Self {
            prefix: [0; 256],
            ranges: [CodeRange::default(); 16],
            symbols: [0; 256],
        };
        table
            .symbols
            .get_mut(..symbols.len())?
            .copy_from_slice(symbols);
        let mut code = 0_u32;
        let mut offset = 0;
        for (index, &count) in counts.iter().enumerate() {
            let length = index + 1;
            let end = code + u32::from(count);
            // Oversubscribed codes and all-ones codes are forbidden. The latter
            // would be ambiguous with the padding at the end of a scan.
            if end >= 1 << length {
                return None;
            }
            table.ranges[index] = CodeRange {
                first: code,
                count: u32::from(count),
                offset,
            };
            for (relative, symbol) in symbols
                .get(offset..offset + usize::from(count))?
                .iter()
                .enumerate()
            {
                if length <= 8 {
                    let suffixes = 1 << (8 - length);
                    let prefix = (code as usize + relative) * suffixes;
                    table.prefix[prefix..prefix + suffixes]
                        .fill((length as u16) << 8 | u16::from(*symbol));
                }
            }
            offset += usize::from(count);
            code = end * 2;
        }
        (offset == symbols.len()).then_some(table)
    }

    fn decode(&self, bits: &mut Bits<'_>) -> Option<u8> {
        let (mut code, start) = if let Some(prefix) = bits.peek(8) {
            let entry = self.prefix[usize::from(prefix)];
            if entry != 0 {
                bits.buffered -= (entry >> 8) as u8;
                return Some(entry as u8);
            }
            bits.buffered -= 8;
            (u32::from(prefix), 8)
        } else {
            (0, 0)
        };
        for range in &self.ranges[start..] {
            code = (code << 1) | u32::from(bits.read(1)?);
            if let Some(relative) = code.checked_sub(range.first)
                && relative < range.count
            {
                return self.symbols.get(range.offset + relative as usize).copied();
            }
        }
        None
    }
}

#[derive(Default)]
pub(super) struct ScanState {
    predictors: [i32; 4],
    pub(super) eob_run: u16,
}

impl ScanState {
    pub(super) fn decode(
        &mut self,
        bits: &mut Bits<'_>,
        scan: &Scan<'_>,
        channel: &ScanChannel<'_>,
        block: &mut Block,
    ) -> Option<()> {
        match scan.kind {
            ScanKind::Sequential => {
                self.dc_first(bits, channel, block, 0)?;
                sequential_ac(bits, channel.ac?, block)
            }
            ScanKind::DcFirst => self.dc_first(bits, channel, block, scan.low),
            ScanKind::DcRefine => {
                block[0] |= (bits.read(1)? as i16) << scan.low;
                Some(())
            }
            ScanKind::AcFirst => self.ac_first(
                bits,
                channel.ac?,
                block,
                &ZIGZAG[scan.first..=scan.last],
                scan.low,
            ),
            ScanKind::AcRefine => self.ac_refine(
                bits,
                channel.ac?,
                block,
                &ZIGZAG[scan.first..=scan.last],
                scan.low,
            ),
        }
    }

    fn dc_first(
        &mut self,
        bits: &mut Bits<'_>,
        channel: &ScanChannel<'_>,
        block: &mut Block,
        low: u8,
    ) -> Option<()> {
        let size = channel.dc?.decode(bits)?;
        if size > 11 {
            return None;
        }
        let previous = &mut self.predictors[channel.index];
        *previous = previous.checked_add(bits.signed(size)?)?;
        block[0] = i16::try_from(previous.checked_mul(1 << low)?).ok()?;
        Some(())
    }

    fn ac_first(
        &mut self,
        bits: &mut Bits<'_>,
        huffman: &Huffman,
        block: &mut Block,
        mut band: &[usize],
        low: u8,
    ) -> Option<()> {
        if self.eob_run != 0 {
            self.eob_run -= 1;
            return Some(());
        }
        while !band.is_empty() {
            let symbol = huffman.decode(bits)?;
            let (run, size) = (symbol >> 4, symbol & 15);
            match size {
                0 if run == 15 => band = band.get(16..)?,
                0 => {
                    self.eob_run = (1_u16 << run) + bits.read(run)? - 1;
                    break;
                }
                1..=10 => {
                    let (&coefficient, rest) = band.get(usize::from(run)..)?.split_first()?;
                    block[coefficient] = i16::try_from(bits.signed(size)? * (1 << low)).ok()?;
                    band = rest;
                }
                _ => return None,
            }
        }
        Some(())
    }

    fn ac_refine(
        &mut self,
        bits: &mut Bits<'_>,
        huffman: &Huffman,
        block: &mut Block,
        mut band: &[usize],
        low: u8,
    ) -> Option<()> {
        let delta = 1_i16 << low;
        if self.eob_run == 0 {
            while !band.is_empty() {
                let symbol = huffman.decode(bits)?;
                let (run, size) = (symbol >> 4, symbol & 15);
                let (mut zeros, new) = match size {
                    0 if run == 15 => (16, None),
                    0 => {
                        self.eob_run = (1_u16 << run) + bits.read(run)?;
                        break;
                    }
                    1 => (run, Some(if bits.read(1)? == 0 { -delta } else { delta })),
                    _ => return None,
                };
                loop {
                    let (&index, rest) = band.split_first()?;
                    let coefficient = &mut block[index];
                    band = rest;
                    if *coefficient != 0 {
                        refine(bits, coefficient, delta)?;
                    } else if zeros == 0 {
                        *coefficient = new?;
                        break;
                    } else {
                        zeros -= 1;
                        if zeros == 0 && new.is_none() {
                            break;
                        }
                    }
                }
            }
        }
        if self.eob_run != 0 {
            for &index in band {
                let coefficient = &mut block[index];
                if *coefficient != 0 {
                    refine(bits, coefficient, delta)?;
                }
            }
            self.eob_run -= 1;
        }
        Some(())
    }
}

fn sequential_ac(bits: &mut Bits<'_>, huffman: &Huffman, block: &mut Block) -> Option<()> {
    let mut tail = &ZIGZAG[1..];
    while !tail.is_empty() {
        let symbol = huffman.decode(bits)?;
        let (run, size) = (symbol >> 4, symbol & 15);
        match size {
            0 if run == 15 => tail = tail.get(16..)?,
            0 if run == 0 => break,
            1..=10 => {
                let (&coefficient, rest) = tail.get(usize::from(run)..)?.split_first()?;
                block[coefficient] = bits.signed(size)? as i16;
                tail = rest;
            }
            _ => return None,
        }
    }
    Some(())
}

fn refine(bits: &mut Bits<'_>, coefficient: &mut i16, delta: i16) -> Option<()> {
    if bits.read(1)? != 0 {
        *coefficient = coefficient.checked_add(if *coefficient < 0 { -delta } else { delta })?;
    }
    Some(())
}

// Default Huffman tables from ITU-T T.81 Annex K, used by AVI1 streams
// with omitted DHT segments. Normal JPEGs use the tables they carry.
pub(super) const DEFAULT_DC_SYMBOLS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

pub(super) type DefaultTables = ([u8; 16], [u8; 16], [u8; 162]);

pub(super) const DEFAULT_TABLES: [DefaultTables; 2] = [
    (
        [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0],
        [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125],
        [
            0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51,
            0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1,
            0x15, 0x52, 0xD1, 0xF0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18,
            0x19, 0x1A, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39,
            0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57,
            0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74, 0x75,
            0x76, 0x77, 0x78, 0x79, 0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x92,
            0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7,
            0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3,
            0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8,
            0xD9, 0xDA, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF1, 0xF2,
            0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
        ],
    ),
    (
        [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
        [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119],
        [
            0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07,
            0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09,
            0x23, 0x33, 0x52, 0xF0, 0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25,
            0xF1, 0x17, 0x18, 0x19, 0x1A, 0x26, 0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38,
            0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x53, 0x54, 0x55, 0x56,
            0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x73, 0x74,
            0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
            0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5,
            0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA,
            0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6,
            0xD7, 0xD8, 0xD9, 0xDA, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF2,
            0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA,
        ],
    ),
];
