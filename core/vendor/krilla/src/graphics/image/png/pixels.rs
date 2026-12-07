//! PNG scanline reconstruction and Adam7 placement.

use super::{Color, Header, MAX_PNG_WORKING_BYTES};
use crate::graphics::image::parser::RasterHeaderError;
use RasterHeaderError::Invalid;

#[derive(Clone, Copy)]
struct Pass {
    x: usize,
    y: usize,
    dx: usize,
    dy: usize,
}

const STRAIGHT: &[Pass] = &[Pass {
    x: 0,
    y: 0,
    dx: 1,
    dy: 1,
}];
const ADAM7: &[Pass] = &[
    Pass {
        x: 0,
        y: 0,
        dx: 8,
        dy: 8,
    },
    Pass {
        x: 4,
        y: 0,
        dx: 8,
        dy: 8,
    },
    Pass {
        x: 0,
        y: 4,
        dx: 4,
        dy: 8,
    },
    Pass {
        x: 2,
        y: 0,
        dx: 4,
        dy: 4,
    },
    Pass {
        x: 0,
        y: 2,
        dx: 2,
        dy: 4,
    },
    Pass {
        x: 1,
        y: 0,
        dx: 2,
        dy: 2,
    },
    Pass {
        x: 0,
        y: 1,
        dx: 1,
        dy: 2,
    },
];

#[derive(Clone, Copy)]
struct ActivePass {
    pass: Pass,
    row: usize,
    width: usize,
    height: usize,
    row_bytes: usize,
}

pub(super) fn decode(
    header: &Header,
    compressed: &[u8],
    palette: &[u8],
    transparency: Option<&[u8]>,
) -> Result<Vec<u8>, RasterHeaderError> {
    let mut rows = Rows::new(header, palette, transparency)?;
    // PNG permits unused trailing bytes in the last IDAT. Decode exactly
    // one zlib stream and require its output to fill exactly the given rows.
    rentnerpdf_deflate::inflate_zlib(compressed, |bytes| rows.receive(bytes)).map_err(|error| {
        match error {
            rentnerpdf_deflate::InflateError::Invalid => Invalid("invalid PNG compressed data"),
            rentnerpdf_deflate::InflateError::Output(error) => error,
        }
    })?;
    if rows.active.is_some() {
        return Err(Invalid("not enough PNG pixel data"));
    }
    Ok(rows.pixels)
}

struct Rows<'a> {
    color: Color,
    depth: usize,
    raw_bits_per_pixel: usize,
    pixel_bytes: usize,
    width: usize,
    height: usize,
    palette: &'a [u8],
    transparency: Option<&'a [u8]>,
    passes: std::slice::Iter<'static, Pass>,
    active: Option<ActivePass>,
    row: Vec<u8>,
    previous: Vec<u8>,
    pixels: Vec<u8>,
}

impl<'a> Rows<'a> {
    fn new(
        header: &Header,
        palette: &'a [u8],
        transparency: Option<&'a [u8]>,
    ) -> Result<Self, RasterHeaderError> {
        let width = header.size.0 as usize;
        let height = header.size.1 as usize;
        let depth = usize::from(header.depth);
        let raw_bits_per_pixel = depth * header.color.samples();
        let channels = if header.color == Color::Indexed {
            3
        } else {
            header.color.samples()
        };
        let pixel_bytes = (channels + usize::from(transparency.is_some())) * depth.div_ceil(8);
        let too_large = Invalid("PNG image is too large");
        let row_bytes = width
            .checked_mul(raw_bits_per_pixel)
            .ok_or(too_large)?
            .div_ceil(8)
            + 1;
        if row_bytes > MAX_PNG_WORKING_BYTES {
            return Err(too_large);
        }
        let output = width
            .checked_mul(height)
            .and_then(|pixels| pixels.checked_mul(pixel_bytes))
            .ok_or(too_large)?;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(output).map_err(|_| too_large)?;
        pixels.resize(output, 0);
        let mut row = Vec::new();
        let mut previous = Vec::new();
        row.try_reserve_exact(row_bytes).map_err(|_| too_large)?;
        previous
            .try_reserve_exact(row_bytes)
            .map_err(|_| too_large)?;
        let mut rows = Self {
            color: header.color,
            depth,
            raw_bits_per_pixel,
            pixel_bytes,
            width,
            height,
            palette,
            transparency,
            passes: if header.interlaced { ADAM7 } else { STRAIGHT }.iter(),
            active: None,
            row,
            previous,
            pixels,
        };
        rows.next_pass();
        Ok(rows)
    }

    fn next_pass(&mut self) {
        self.previous.clear();
        self.active = self.passes.find_map(|&pass| {
            let width = self.width.saturating_sub(pass.x).div_ceil(pass.dx);
            let height = self.height.saturating_sub(pass.y).div_ceil(pass.dy);
            (width != 0 && height != 0).then_some(ActivePass {
                pass,
                row: 0,
                width,
                height,
                row_bytes: (width * self.raw_bits_per_pixel).div_ceil(8) + 1,
            })
        });
    }

    fn receive(&mut self, mut bytes: &[u8]) -> Result<(), RasterHeaderError> {
        while !bytes.is_empty() {
            let mut active = self.active.ok_or(Invalid("too much PNG pixel data"))?;
            let fill = bytes.len().min(active.row_bytes - self.row.len());
            let (part, rest) = bytes.split_at(fill);
            self.row.extend_from_slice(part);
            bytes = rest;

            if self.row.len() == active.row_bytes {
                let (filter, row) = self.row.split_first_mut().ok_or(Invalid("empty PNG row"))?;
                reverse_filter(
                    *filter,
                    row,
                    self.previous.get(1..).unwrap_or_default(),
                    self.raw_bits_per_pixel.div_ceil(8),
                )?;
                self.place_row(active)?;
                std::mem::swap(&mut self.row, &mut self.previous);
                self.row.clear();
                active.row += 1;
                if active.row == active.height {
                    self.next_pass();
                } else {
                    self.active = Some(active);
                }
            }
        }
        Ok(())
    }

    fn place_row(&mut self, active: ActivePass) -> Result<(), RasterHeaderError> {
        let packed = &self.row[1..];
        let stride = self.width * self.pixel_bytes;
        let row_start = (active.pass.y + active.row * active.pass.dy) * stride;
        let output = &mut self.pixels[row_start..row_start + stride];
        if active.pass.dx == 1
            && self.depth >= 8
            && self.color != Color::Indexed
            && self.transparency.is_none()
        {
            output.copy_from_slice(packed);
            return Ok(());
        }

        for (index, output) in output
            .chunks_exact_mut(self.pixel_bytes)
            .skip(active.pass.x)
            .step_by(active.pass.dx)
            .take(active.width)
            .enumerate()
        {
            if self.color == Color::Indexed {
                let index = usize::from(packed_sample(packed, index, self.depth));
                let color = self
                    .palette
                    .get(index * 3..index * 3 + 3)
                    .ok_or(Invalid("PNG palette index is out of range"))?;
                output[..3].copy_from_slice(color);
                if let Some(alpha) = self.transparency {
                    output[3] = alpha.get(index).copied().unwrap_or(255);
                }
            } else if self.depth < 8 {
                let sample = packed_sample(packed, index, self.depth);
                let max_sample = (1 << self.depth) - 1;
                output[0] = sample * (255 / max_sample);
                if let Some(key) = self.transparency {
                    output[1] = if key == [sample] { 0 } else { 255 };
                }
            } else {
                let size = self.raw_bits_per_pixel / 8;
                let sample = &packed[index * size..index * size + size];
                let (color, alpha) = output.split_at_mut(size);
                color.copy_from_slice(sample);
                if let Some(key) = self.transparency {
                    alpha.fill(if key == sample { 0 } else { 255 });
                }
            }
        }
        Ok(())
    }
}

fn packed_sample(row: &[u8], index: usize, depth: usize) -> u8 {
    let bit = index * depth;
    let shift = 8 - depth - bit % 8;
    (row[bit / 8] >> shift) & ((1_u16 << depth) - 1) as u8
}

fn reverse_filter(
    filter: u8,
    row: &mut [u8],
    previous: &[u8],
    stride: usize,
) -> Result<(), RasterHeaderError> {
    match filter {
        0 => {}
        1 => {
            for index in stride..row.len() {
                row[index] = row[index].wrapping_add(row[index - stride]);
            }
        }
        2 => {
            for (byte, above) in row.iter_mut().zip(previous) {
                *byte = byte.wrapping_add(*above);
            }
        }
        3 | 4 => {
            for index in 0..row.len() {
                let left_index = index.checked_sub(stride);
                let left = left_index.map_or(0, |left| row[left]);
                let above = previous.get(index).copied().unwrap_or(0);
                let upper_left = left_index
                    .and_then(|left| previous.get(left))
                    .copied()
                    .unwrap_or(0);
                let predictor = if filter == 3 {
                    ((u16::from(left) + u16::from(above)) / 2) as u8
                } else {
                    paeth(left, above, upper_left)
                };
                row[index] = row[index].wrapping_add(predictor);
            }
        }
        _ => return Err(Invalid("invalid PNG scanline filter")),
    }
    Ok(())
}

fn paeth(left: u8, above: u8, upper_left: u8) -> u8 {
    let (a, b, c) = (i16::from(left), i16::from(above), i16::from(upper_left));
    let prediction = a + b - c;
    let (da, db, dc) = (
        (prediction - a).abs(),
        (prediction - b).abs(),
        (prediction - c).abs(),
    );
    if da <= db && da <= dc {
        left
    } else if db <= dc {
        above
    } else {
        upper_left
    }
}
