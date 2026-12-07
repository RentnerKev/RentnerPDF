//! VP8 key frames with 4:2:0 chroma sampling (RFC 6386).

mod bool_decoder;
mod coefficients;
mod filter;
mod predict;
mod tables;

use self::bool_decoder::BoolDecoder;
use self::coefficients::{
    inverse_dct, inverse_walsh, Block, Coefficients, Context, Kind, Quantization,
};
use self::filter::Filter;
use self::predict::Modes;
use super::{byte_count, le24, reserved, Error, Result};

pub(super) fn header(data: &[u8]) -> Result<(usize, usize)> {
    let bytes = data.first_chunk::<10>().ok_or(Error::Truncated)?;
    if bytes[0] & 1 != 0 || bytes[3..6] != [0x9d, 0x01, 0x2a] {
        return Err(Error::Invalid("invalid VP8 key frame header"));
    }
    let width = usize::from(u16::from_le_bytes([bytes[6], bytes[7]]) & 0x3fff);
    let height = usize::from(u16::from_le_bytes([bytes[8], bytes[9]]) & 0x3fff);
    if width == 0 || height == 0 {
        return Err(Error::Invalid("zero VP8 image dimensions"));
    }
    Ok((width, height))
}

pub(super) fn decode(
    data: &[u8],
    width: usize,
    height: usize,
    rgba: bool,
    alpha: Option<&[u8]>,
) -> Result<Vec<u8>> {
    let control_len = le24(data[0], data[1], data[2]) >> 5;
    let (control, payload) = data[10..]
        .split_at_checked(control_len)
        .ok_or(Error::Truncated)?;
    let mut control = BoolDecoder::new(control);
    let header = FrameHeader::read(&mut control)?;
    let mut partitions = token_partitions(payload, header.partitions)?;

    let columns = width.div_ceil(16);
    let rows = height.div_ceil(16);
    let mut frame = Frame {
        y: Plane::new(columns * 16, rows * 16)?,
        u: Plane::new(columns * 8, rows * 8)?,
        v: Plane::new(columns * 8, rows * 8)?,
    };
    let mut above_modes = vec![[0; 4]; columns];
    let mut above_context: Vec<_> = (0..columns).map(|_| Context::default()).collect();
    let mut filter_info = reserved(columns * rows)?;

    for row in 0..rows {
        let mut left_modes = [0; 4];
        let mut left_context = Context::default();
        let tokens = &mut partitions[row % header.partitions];
        for column in 0..columns {
            let segment = match header.segment_prob {
                Some(prob) => control.symbol(&[2, 4, 0, -1, -2, -3], &prob, 0),
                None => 0,
            };
            let skip = header.skip_prob.is_some_and(|prob| control.bit(prob));
            let modes = Modes::read(&mut control, &mut above_modes[column], &mut left_modes);
            let use_subblocks = modes.uses_subblocks();
            let context = &mut above_context[column];
            let mut residual = [[0; 16]; 24];
            if skip {
                context.y.fill(false);
                context.u.fill(false);
                context.v.fill(false);
                left_context.y.fill(false);
                left_context.u.fill(false);
                left_context.v.fill(false);
                if !use_subblocks {
                    context.walsh = false;
                    left_context.walsh = false;
                }
            } else {
                header.residuals(
                    tokens,
                    segment,
                    use_subblocks,
                    context,
                    &mut left_context,
                    &mut residual,
                );
            }
            if control.truncated() || (!skip && tokens.truncated()) {
                return Err(Error::Truncated);
            }
            let filter_inner = use_subblocks || residual.iter().flatten().any(|&value| value != 0);
            modes.reconstruct(
                column,
                row,
                [&mut frame.y, &mut frame.u, &mut frame.v],
                &residual,
            );
            filter_info.push((segment, use_subblocks, filter_inner));
        }
    }

    if header.filter.level != 0 {
        for (index, (segment, subblocks, inner)) in filter_info.into_iter().enumerate() {
            let level = (header.segment_filter[segment]
                + if subblocks { header.subblock_delta } else { 0 })
            .clamp(0, 63);
            if level == 0 {
                continue;
            }
            let filter = Filter {
                level,
                ..header.filter
            };
            let (x, y) = (index % columns, index / columns);
            filter.plane(&mut frame.y, 16 * x, 16 * y, 16, inner);
            if !filter.simple {
                filter.plane(&mut frame.u, 8 * x, 8 * y, 8, inner);
                filter.plane(&mut frame.v, 8 * x, 8 * y, 8, inner);
            }
        }
    }

    frame.rgb(width, height, rgba, alpha)
}

fn token_partitions(data: &[u8], count: usize) -> Result<Vec<BoolDecoder<'_>>> {
    let (sizes, mut payload) = data
        .split_at_checked(3 * (count - 1))
        .ok_or(Error::Truncated)?;
    let mut partitions = Vec::with_capacity(count);
    for &[a, b, c] in sizes.as_chunks::<3>().0 {
        let (part, remaining) = payload
            .split_at_checked(le24(a, b, c))
            .ok_or(Error::Truncated)?;
        partitions.push(BoolDecoder::new(part));
        payload = remaining;
    }
    partitions.push(BoolDecoder::new(payload));
    Ok(partitions)
}

struct FrameHeader {
    segment_prob: Option<[u8; 3]>,
    quant: [Quantization; 4],
    segment_filter: [i32; 4],
    subblock_delta: i32,
    filter: Filter,
    partitions: usize,
    skip_prob: Option<u8>,
    coefficients: Coefficients,
}

impl FrameHeader {
    fn read(bits: &mut BoolDecoder<'_>) -> Result<Self> {
        if bits.flag() {
            return Err(Error::Invalid("unsupported VP8 color space"));
        }
        bits.flag(); // Pixel type (clamping hint).
        let mut quant_delta = [0; 4];
        let mut filter_delta = [0; 4];
        let mut absolute = false;
        let mut segment_prob = None;
        if bits.flag() {
            let update_map = bits.flag();
            if bits.flag() {
                absolute = bits.flag();
                quant_delta = std::array::from_fn(|_| bits.optional_signed(7));
                filter_delta = std::array::from_fn(|_| bits.optional_signed(6));
            }
            if update_map {
                segment_prob = Some(std::array::from_fn(|_| {
                    if bits.flag() {
                        bits.literal(8)
                    } else {
                        255
                    }
                }));
            }
        }

        let filter = Filter {
            simple: bits.flag(),
            level: i32::from(bits.literal(6)),
            sharpness: i32::from(bits.literal(3)),
        };
        let mut intra_delta = 0;
        let mut subblock_delta = 0;
        if bits.flag() && bits.flag() {
            intra_delta = bits.optional_signed(6);
            for _ in 0..3 {
                bits.optional_signed(6); // Non-key-frame reference deltas.
            }
            subblock_delta = bits.optional_signed(6);
            for _ in 0..3 {
                bits.optional_signed(6); // Inter prediction mode deltas.
            }
        }

        let partitions = 1 << bits.literal(2);
        let base_quant = i32::from(bits.literal(7));
        let deltas = std::array::from_fn(|_| bits.optional_signed(4));
        let quant = quant_delta
            .map(|index| Quantization::new(index + if absolute { 0 } else { base_quant }, deltas));
        let segment_filter = filter_delta.map(|level| {
            (level + if absolute { 0 } else { filter.level }).clamp(0, 63) + intra_delta
        });
        bits.flag(); // Entropy refresh only matters to a later interframe.
        let coefficients = Coefficients::read(bits);
        let skip_prob = bits.flag().then(|| bits.literal(8));
        if bits.truncated() {
            return Err(Error::Truncated);
        }
        Ok(Self {
            segment_prob,
            quant,
            segment_filter,
            subblock_delta,
            filter,
            partitions,
            skip_prob,
            coefficients,
        })
    }

    fn residuals(
        &self,
        tokens: &mut BoolDecoder<'_>,
        segment: usize,
        subblocks: bool,
        above: &mut Context,
        left: &mut Context,
        out: &mut [Block; 24],
    ) {
        let quant = &self.quant[segment];
        let mut walsh = [0; 16];
        let y_kind = if subblocks {
            Kind::Y
        } else {
            self.coefficients.block(
                tokens,
                Kind::Walsh,
                quant.walsh,
                &mut above.walsh,
                &mut left.walsh,
                &mut walsh,
            );
            inverse_walsh(&mut walsh);
            Kind::YWithWalsh
        };
        for (index, output) in out[..16].iter_mut().enumerate() {
            output[0] = walsh[index];
            self.coefficients.block(
                tokens,
                y_kind,
                quant.y,
                &mut above.y[index % 4],
                &mut left.y[index / 4],
                output,
            );
            inverse_dct(output);
        }
        let (u, v) = out[16..].split_at_mut(4);
        for (blocks, above, left) in [
            (u, &mut above.u, &mut left.u),
            (v, &mut above.v, &mut left.v),
        ] {
            for (index, block) in blocks.iter_mut().enumerate() {
                self.coefficients.block(
                    tokens,
                    Kind::Chroma,
                    quant.chroma,
                    &mut above[index % 2],
                    &mut left[index / 2],
                    block,
                );
                inverse_dct(block);
            }
        }
    }
}

struct Frame {
    y: Plane,
    u: Plane,
    v: Plane,
}

impl Frame {
    fn rgb(self, width: usize, height: usize, rgba: bool, alpha: Option<&[u8]>) -> Result<Vec<u8>> {
        let mut bytes = reserved(byte_count(width, height, if rgba { 4 } else { 3 })?)?;
        let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
        for y in 0..height {
            let adjacent_y = adjacent(y, chroma_height);
            for x in 0..width {
                let adjacent_x = adjacent(x, chroma_width);
                let u = self.u.chroma(x / 2, y / 2, adjacent_x, adjacent_y);
                let v = self.v.chroma(x / 2, y / 2, adjacent_x, adjacent_y);
                bytes.extend_from_slice(&yuv_to_rgb(self.y.get(x, y), u, v));
                if rgba {
                    bytes.push(alpha.map_or(255, |plane| plane[y * width + x]));
                }
            }
        }
        Ok(bytes)
    }
}

struct Plane {
    stride: usize,
    pixels: Vec<u8>,
}

impl Plane {
    fn new(stride: usize, height: usize) -> Result<Self> {
        let count = byte_count(stride, height, 1)?;
        let mut pixels = reserved(count)?;
        pixels.resize(count, 0);
        Ok(Self { stride, pixels })
    }

    fn get(&self, x: usize, y: usize) -> u8 {
        self.pixels[y * self.stride + x]
    }

    fn chroma(&self, x: usize, y: usize, other_x: usize, other_y: usize) -> u8 {
        let get = |x, y| u16::from(self.get(x, y));
        ((9 * get(x, y) + 3 * (get(other_x, y) + get(x, other_y)) + get(other_x, other_y) + 8) >> 4)
            as u8
    }
}

fn adjacent(pixel: usize, limit: usize) -> usize {
    if pixel.is_multiple_of(2) {
        (pixel / 2).saturating_sub(1)
    } else {
        (pixel / 2 + 1).min(limit - 1)
    }
}

fn yuv_to_rgb(y: u8, u: u8, v: u8) -> [u8; 3] {
    // Rec. 601 limited-range conversion, with the fixed-point rounding
    // used by the WebP reference decoder.
    let scale = |component: u8, factor| (i32::from(component) * factor) >> 8;
    let y = scale(y, 19_077);
    [
        clamp((y + scale(v, 26_149) - 14_234) >> 6),
        clamp((y - scale(u, 6_419) - scale(v, 13_320) + 8_708) >> 6),
        clamp((y + scale(u, 33_050) - 17_685) >> 6),
    ]
}

fn clamp(value: i32) -> u8 {
    value.clamp(0, 255) as u8
}
