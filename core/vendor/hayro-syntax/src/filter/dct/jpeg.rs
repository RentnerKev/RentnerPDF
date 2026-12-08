//! Eight-bit Huffman DCT JPEG decoding for PDF image streams (ITU-T T.81).

mod entropy;
mod pixels;

use self::entropy::{Bits, Huffman, ScanState};
use self::pixels::{Plane, Transform};
use alloc::vec::Vec;
use smallvec::SmallVec;

type Block = [i16; 64];
type Quantization = [u16; 64];
const UNSEEN: u8 = u8::MAX;
// Indices of the frequencies in row order as they appear in a JPEG scan.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

pub(super) struct Decoded {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) channels: usize,
    pub(super) pixels: Vec<u8>,
}

pub(super) fn decode(
    source: &[u8],
    pdf_size: (usize, usize),
    channels: Option<u8>,
    color_transform: Option<u8>,
) -> Option<Decoded> {
    let mut input = Cursor(source.strip_prefix(&[0xFF, 0xD8])?);
    let mut tables = Tables::default();
    let mut frame = None;
    let mut restart_interval = 0;
    let mut adobe = None;
    let mut jfif = false;
    let mut motion_jpeg = false;

    let eoi = loop {
        if input.0.is_empty() {
            break false;
        }
        let marker = input.marker()?;
        match marker {
            0xD9 => break true,
            0x01 => continue,
            0xC0..=0xC2 | 0xC4 | 0xDA | 0xDB | 0xDD | 0xE0..=0xFE => {}
            _ => return None,
        }
        let mut segment = Cursor(input.segment()?);
        match marker {
            0xC0..=0xC2 => {
                if frame.is_some() {
                    return None;
                }
                frame = Some(Frame::parse(segment, marker == 0xC2, pdf_size)?);
            }
            0xC4 => tables.read_huffman(segment)?,
            0xDB => tables.read_quantization(segment)?,
            0xDD => {
                restart_interval = usize::from(segment.word()?);
                if !segment.0.is_empty() {
                    return None;
                }
            }
            0xDA => {
                if motion_jpeg {
                    tables.complete_motion_jpeg()?;
                }
                frame
                    .as_mut()?
                    .decode_scan(segment, &tables, restart_interval, &mut input)?;
            }
            0xE0 => {
                jfif |= segment.0.starts_with(b"JFIF\0");
                motion_jpeg |= segment.0.starts_with(b"AVI1");
            }
            0xEE if segment.0.starts_with(b"Adobe") => {
                adobe = segment.0.get(11).copied().filter(|&value| value <= 2);
            }
            _ => {}
        }
    };
    let frame = frame?;
    // Some sequential PDF images omit EOI. Keep accepting a complete scan
    // in this case. Progressive images need a marker to end the scan series.
    if !eoi && frame.progressive {
        return None;
    }
    frame.finish(channels, adobe, jfif, color_transform)
}

#[derive(Clone, Copy)]
struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(head)
    }

    fn byte(&mut self) -> Option<u8> {
        let (&first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(first)
    }

    fn word(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }

    fn marker(&mut self) -> Option<u8> {
        if self.byte()? != 0xFF {
            return None;
        }
        loop {
            match self.byte()? {
                0xFF => {}
                0 => return None,
                marker => return Some(marker),
            }
        }
    }

    fn segment(&mut self) -> Option<&'a [u8]> {
        let length = usize::from(self.word()?).checked_sub(2)?;
        self.take(length)
    }
}

#[derive(Default)]
struct Tables {
    quant: [Option<Quantization>; 4],
    dc: [Option<Huffman>; 4],
    ac: [Option<Huffman>; 4],
}

impl Tables {
    fn read_quantization(&mut self, mut data: Cursor<'_>) -> Option<()> {
        while let Some(selector) = data.byte() {
            let mut values = [0; 64];
            for index in ZIGZAG {
                let value = match selector >> 4 {
                    0 => u16::from(data.byte()?),
                    1 => data.word()?,
                    _ => return None,
                };
                if value == 0 {
                    return None;
                }
                values[index] = value;
            }
            *self.quant.get_mut(usize::from(selector & 15))? = Some(values);
        }
        Some(())
    }

    fn read_huffman(&mut self, mut data: Cursor<'_>) -> Option<()> {
        while let Some(selector) = data.byte() {
            let tables = match selector >> 4 {
                0 => &mut self.dc,
                1 => &mut self.ac,
                _ => return None,
            };
            let counts: &[u8; 16] = data.take(16)?.try_into().ok()?;
            let symbols = data.take(counts.iter().map(|&count| usize::from(count)).sum())?;
            *tables.get_mut(usize::from(selector & 15))? = Some(Huffman::new(counts, symbols)?);
        }
        Some(())
    }

    fn complete_motion_jpeg(&mut self) -> Option<()> {
        for (index, (dc_counts, ac_counts, ac_symbols)) in
            entropy::DEFAULT_TABLES.iter().enumerate()
        {
            if self.dc[index].is_none() {
                self.dc[index] = Some(Huffman::new(dc_counts, &entropy::DEFAULT_DC_SYMBOLS)?);
            }
            if self.ac[index].is_none() {
                self.ac[index] = Some(Huffman::new(ac_counts, ac_symbols)?);
            }
        }
        Some(())
    }
}

struct Frame {
    width: usize,
    height: usize,
    progressive: bool,
    repaired_size: bool,
    max_h: usize,
    max_v: usize,
    mcu_cols: usize,
    mcu_rows: usize,
    components: SmallVec<[Component; 4]>,
}

struct Component {
    id: u8,
    h: usize,
    v: usize,
    quant_id: usize,
    quant: Option<Quantization>,
    levels: [u8; 64],
    coefficients: Vec<Block>,
    pixels: Plane,
}

impl Frame {
    fn parse(mut data: Cursor<'_>, progressive: bool, pdf_size: (usize, usize)) -> Option<Self> {
        if data.byte()? != 8 {
            return None;
        }
        let mut height = usize::from(data.word()?);
        let mut width = usize::from(data.word()?);
        // Some PDFs carry an oversized JPEG frame header. Use the dictionary
        // dimensions in this case, as the PDF preflight also budgets that area.
        let repaired_size = width * height > pdf_size.0 * pdf_size.1;
        if repaired_size {
            (width, height) = pdf_size;
        }
        if width == 0 || height == 0 {
            return None;
        }

        let count = usize::from(data.byte()?);
        if !(1..=4).contains(&count) || data.0.len() != 3 * count {
            return None;
        }
        let mut components: SmallVec<[Component; 4]> = SmallVec::new();
        let mut max_h = 1;
        let mut max_v = 1;
        for _ in 0..count {
            let id = data.byte()?;
            let sampling = data.byte()?;
            let h = usize::from(sampling >> 4);
            let v = usize::from(sampling & 15);
            let quant_id = usize::from(data.byte()?);
            if !(1..=4).contains(&h)
                || !(1..=4).contains(&v)
                || quant_id > 3
                || components.iter().any(|component| component.id == id)
            {
                return None;
            }
            max_h = max_h.max(h);
            max_v = max_v.max(v);
            components.push(Component {
                id,
                h,
                v,
                quant_id,
                quant: None,
                levels: [UNSEEN; 64],
                coefficients: Vec::new(),
                pixels: Plane::default(),
            });
        }
        for component in &mut components {
            component.pixels.width = (width * component.h).div_ceil(max_h);
            component.pixels.height = (height * component.v).div_ceil(max_v);
        }
        Some(Self {
            width,
            height,
            progressive,
            repaired_size,
            max_h,
            max_v,
            mcu_cols: width.div_ceil(8 * max_h),
            mcu_rows: height.div_ceil(8 * max_v),
            components,
        })
    }

    fn decode_scan(
        &mut self,
        data: Cursor<'_>,
        tables: &Tables,
        restart_interval: usize,
        input: &mut Cursor<'_>,
    ) -> Option<()> {
        let scan = Scan::parse(data, self, tables)?;
        let interleaved = scan.channels.len() > 1;
        let (cols, rows) = if interleaved {
            (self.mcu_cols, self.mcu_rows)
        } else {
            let plane = &self.components[scan.channels[0].index].pixels;
            (plane.width.div_ceil(8), plane.height.div_ceil(8))
        };
        let mut entropy = Bits::new(*input);
        let mut state = ScanState::default();
        let mut restart = 0;
        for y in 0..rows {
            for x in 0..cols {
                let index = y * cols + x;
                if restart_interval != 0 && index != 0 && index % restart_interval == 0 {
                    if state.eob_run != 0 {
                        return None;
                    }
                    entropy.restart(restart)?;
                    restart = (restart + 1) & 7;
                    state = ScanState::default();
                }
                for channel in &scan.channels {
                    let component = &mut self.components[channel.index];
                    let (h, v) = if interleaved {
                        (component.h, component.v)
                    } else {
                        (1, 1)
                    };
                    for dy in 0..v {
                        for dx in 0..h {
                            let block_x = x * h + dx;
                            let block_y = y * v + dy;
                            if self.progressive {
                                let stride = self.mcu_cols * component.h;
                                let limit = stride.checked_mul(self.mcu_rows * component.v)?;
                                let offset = block_y * stride + block_x;
                                grow(&mut component.coefficients, offset + 1, limit, [0; 64])?;
                                state.decode(
                                    &mut entropy,
                                    &scan,
                                    channel,
                                    &mut component.coefficients[offset],
                                )?;
                            } else {
                                let mut block = [0; 64];
                                state.decode(&mut entropy, &scan, channel, &mut block)?;
                                component.pixels.write_block(
                                    block_x,
                                    block_y,
                                    &block,
                                    component.quant.as_ref()?,
                                )?;
                            }
                        }
                    }
                }
            }
        }
        if state.eob_run != 0 && !self.repaired_size {
            return None;
        }
        *input = entropy.finish(self.repaired_size)?;
        Some(())
    }

    fn finish(
        mut self,
        channels: Option<u8>,
        adobe: Option<u8>,
        jfif: bool,
        color_transform: Option<u8>,
    ) -> Option<Decoded> {
        let count = self.components.len();
        if let Some(channels) = channels
            && !matches!(channels, 1 | 3 | 4)
            && usize::from(channels) != count
        {
            return None;
        }
        let is_rgb = self.components.iter().map(|channel| channel.id).eq(*b"RGB");
        let transform = match (count, adobe, color_transform) {
            (3, Some(1 | 2), _) | (3, None, Some(1)) => Transform::YCbCr,
            (3, None, None) if jfif || !is_rgb => Transform::YCbCr,
            (4, Some(2), _) | (4, None, Some(1)) => Transform::Ycck,
            _ => Transform::None,
        };

        for component in &mut self.components {
            if component.levels[0] == UNSEEN {
                return None;
            }
            if self.progressive {
                let coefficients = core::mem::take(&mut component.coefficients);
                let stride = self.mcu_cols * component.h;
                for y in 0..component.pixels.height.div_ceil(8) {
                    for x in 0..component.pixels.width.div_ceil(8) {
                        component.pixels.write_block(
                            x,
                            y,
                            coefficients.get(y * stride + x)?,
                            component.quant.as_ref()?,
                        )?;
                    }
                }
            }
            if component.pixels.data.len() != component.pixels.width * component.pixels.height {
                return None;
            }
        }
        let pixels = pixels::interleave(
            self.width,
            self.height,
            self.max_h,
            self.max_v,
            self.components,
            transform,
        )?;
        Some(Decoded {
            width: self.width,
            height: self.height,
            channels: count,
            pixels,
        })
    }
}

struct ScanChannel<'a> {
    index: usize,
    dc: Option<&'a Huffman>,
    ac: Option<&'a Huffman>,
}

#[derive(Clone, Copy)]
enum ScanKind {
    Sequential,
    DcFirst,
    DcRefine,
    AcFirst,
    AcRefine,
}

struct Scan<'a> {
    kind: ScanKind,
    channels: SmallVec<[ScanChannel<'a>; 4]>,
    first: usize,
    last: usize,
    low: u8,
}

impl<'a> Scan<'a> {
    fn parse(mut data: Cursor<'_>, frame: &mut Frame, tables: &'a Tables) -> Option<Self> {
        let count = usize::from(data.byte()?);
        if count == 0 || count > frame.components.len() || data.0.len() != 2 * count + 3 {
            return None;
        }
        let mut tail = Cursor(data.0.get(2 * count..)?);
        let first = usize::from(tail.byte()?);
        let last = usize::from(tail.byte()?);
        let approximation = tail.byte()?;
        let (high, low) = (approximation >> 4, approximation & 15);
        let kind = if !frame.progressive {
            if (first, last, high, low) != (0, 63, 0, 0) {
                return None;
            }
            ScanKind::Sequential
        } else {
            if first > last || last > 63 || low > 13 || (high != 0 && high != low + 1) {
                return None;
            }
            match (first, last, high) {
                (0, 0, 0) => ScanKind::DcFirst,
                (0, 0, _) => ScanKind::DcRefine,
                (1..=63, _, 0) if count == 1 => ScanKind::AcFirst,
                (1..=63, _, _) if count == 1 => ScanKind::AcRefine,
                _ => return None,
            }
        };

        let mut channels: SmallVec<[ScanChannel<'_>; 4]> = SmallVec::new();
        let mut blocks_per_mcu = 0;
        for _ in 0..count {
            let id = data.byte()?;
            let index = frame
                .components
                .iter()
                .position(|channel| channel.id == id)?;
            if channels.iter().any(|channel| channel.index == index) {
                return None;
            }
            let selector = data.byte()?;
            let dc = tables.dc.get(usize::from(selector >> 4))?.as_ref();
            let ac = tables.ac.get(usize::from(selector & 15))?.as_ref();
            if matches!(kind, ScanKind::Sequential | ScanKind::DcFirst) && dc.is_none()
                || matches!(
                    kind,
                    ScanKind::Sequential | ScanKind::AcFirst | ScanKind::AcRefine
                ) && ac.is_none()
            {
                return None;
            }

            let component = &mut frame.components[index];
            if first != 0 && component.levels[0] == UNSEEN {
                return None;
            }
            let previous = if high == 0 { UNSEEN } else { high };
            for level in component.levels.get_mut(first..=last)? {
                if *level != previous {
                    return None;
                }
                *level = low;
            }
            if component.quant.is_none() {
                component.quant = Some(tables.quant[component.quant_id]?);
            }
            blocks_per_mcu += component.h * component.v;
            channels.push(ScanChannel { index, dc, ac });
        }
        if count > 1 && blocks_per_mcu > 10 {
            return None;
        }
        Some(Self {
            kind,
            channels,
            first,
            last,
            low,
        })
    }
}

// Grow with the decoded blocks. Dimensions alone never reserve a full frame.
fn grow<T: Clone>(values: &mut Vec<T>, length: usize, limit: usize, empty: T) -> Option<()> {
    if length > limit {
        return None;
    }
    if length > values.len() {
        if length > values.capacity() {
            let capacity = values.capacity().saturating_mul(2).max(length).min(limit);
            values.try_reserve_exact(capacity - values.len()).ok()?;
        }
        values.resize(length, empty);
    }
    Some(())
}
