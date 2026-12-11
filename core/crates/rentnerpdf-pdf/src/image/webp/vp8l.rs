//! WebP lossless image streams (RFC 9649 §3), including compressed ALPH.

mod prefix;
mod transforms;

use self::prefix::Prefix;
use self::transforms::Transform;
use super::{Error, Result, pixel_count, reserved};

type Pixel = [u8; 4];

const DISTANCE_MAP: [(i8, i8); 120] = [
    (0, 1),
    (1, 0),
    (1, 1),
    (-1, 1),
    (0, 2),
    (2, 0),
    (1, 2),
    (-1, 2),
    (2, 1),
    (-2, 1),
    (2, 2),
    (-2, 2),
    (0, 3),
    (3, 0),
    (1, 3),
    (-1, 3),
    (3, 1),
    (-3, 1),
    (2, 3),
    (-2, 3),
    (3, 2),
    (-3, 2),
    (0, 4),
    (4, 0),
    (1, 4),
    (-1, 4),
    (4, 1),
    (-4, 1),
    (3, 3),
    (-3, 3),
    (2, 4),
    (-2, 4),
    (4, 2),
    (-4, 2),
    (0, 5),
    (3, 4),
    (-3, 4),
    (4, 3),
    (-4, 3),
    (5, 0),
    (1, 5),
    (-1, 5),
    (5, 1),
    (-5, 1),
    (2, 5),
    (-2, 5),
    (5, 2),
    (-5, 2),
    (4, 4),
    (-4, 4),
    (3, 5),
    (-3, 5),
    (5, 3),
    (-5, 3),
    (0, 6),
    (6, 0),
    (1, 6),
    (-1, 6),
    (6, 1),
    (-6, 1),
    (2, 6),
    (-2, 6),
    (6, 2),
    (-6, 2),
    (4, 5),
    (-4, 5),
    (5, 4),
    (-5, 4),
    (3, 6),
    (-3, 6),
    (6, 3),
    (-6, 3),
    (0, 7),
    (7, 0),
    (1, 7),
    (-1, 7),
    (5, 5),
    (-5, 5),
    (7, 1),
    (-7, 1),
    (4, 6),
    (-4, 6),
    (6, 4),
    (-6, 4),
    (2, 7),
    (-2, 7),
    (7, 2),
    (-7, 2),
    (3, 7),
    (-3, 7),
    (7, 3),
    (-7, 3),
    (5, 6),
    (-5, 6),
    (6, 5),
    (-6, 5),
    (8, 0),
    (4, 7),
    (-4, 7),
    (7, 4),
    (-7, 4),
    (8, 1),
    (8, 2),
    (6, 6),
    (-6, 6),
    (8, 3),
    (5, 7),
    (-5, 7),
    (7, 5),
    (-7, 5),
    (8, 4),
    (6, 7),
    (-6, 7),
    (7, 6),
    (-7, 6),
    (8, 5),
    (7, 7),
    (-7, 7),
    (8, 6),
    (8, 7),
];

pub(super) fn header(data: &[u8]) -> Result<(usize, usize, bool)> {
    let ([magic, a, b, c, d], _) = data.split_first_chunk().ok_or(Error::Truncated)?;
    let fields = u32::from_le_bytes([*a, *b, *c, *d]);
    if *magic != 0x2f || fields >> 29 != 0 {
        return Err(Error::Invalid("invalid VP8L header"));
    }
    Ok((
        (fields & 0x3fff) as usize + 1,
        ((fields >> 14) & 0x3fff) as usize + 1,
        fields & (1 << 28) != 0,
    ))
}

pub(super) fn decode(data: &[u8], mut width: usize, height: usize) -> Result<Vec<Pixel>> {
    let mut bits = BitReader {
        bytes: data,
        value: 0,
        available: 0,
    };
    let mut transforms = Vec::new();
    let mut seen = 0;
    while bits.read(1)? != 0 {
        let kind = bits.read(2)?;
        if seen & (1 << kind) != 0 {
            return Err(Error::Invalid("repeated VP8L transform"));
        }
        seen |= 1 << kind;
        transforms.push(Transform::read(&mut bits, kind, &mut width, height)?);
    }
    let mut pixels = read_pixels(&mut bits, width, height, true)?;
    for transform in transforms.into_iter().rev() {
        transform.invert(&mut pixels, &mut width, height)?;
    }
    Ok(pixels)
}

struct BitReader<'a> {
    bytes: &'a [u8],
    value: u32,
    available: u8,
}

impl BitReader<'_> {
    fn read(&mut self, width: u8) -> Result<u32> {
        while self.available < width {
            let (&byte, rest) = self.bytes.split_first().ok_or(Error::Truncated)?;
            self.value |= u32::from(byte) << self.available;
            self.available += 8;
            self.bytes = rest;
        }
        let result = self.value & ((1 << width) - 1);
        self.value >>= width;
        self.available -= width;
        Ok(result)
    }
}

fn read_pixels(
    bits: &mut BitReader<'_>,
    width: usize,
    height: usize,
    spatial: bool,
) -> Result<Vec<Pixel>> {
    let cache_bits = if bits.read(1)? != 0 {
        let size = bits.read(4)?;
        if !(1..=11).contains(&size) {
            return Err(Error::Invalid("invalid VP8L color cache size"));
        }
        size
    } else {
        0
    };
    let mut cache = ColorCache {
        bits: cache_bits,
        colors: vec![[0; 4]; if cache_bits == 0 { 0 } else { 1 << cache_bits }],
    };

    let (shift, tiles, indices) = if spatial && bits.read(1)? != 0 {
        let shift = bits.read(3)? + 2;
        let tiles = width.div_ceil(1 << shift);
        let map = read_pixels(bits, tiles, height.div_ceil(1 << shift), false)?;
        (
            shift,
            tiles,
            map.into_iter()
                .map(|[r, g, ..]| u16::from_be_bytes([r, g]))
                .collect::<Vec<_>>(),
        )
    } else {
        (0, 0, Vec::new())
    };

    let group_count = indices
        .iter()
        .copied()
        .max()
        .map_or(1, |n| usize::from(n) + 1);
    let mut used = vec![false; group_count];
    if indices.is_empty() {
        used[0] = true;
    }
    for &index in &indices {
        used[usize::from(index)] = true;
    }
    let mut groups = reserved(group_count)?;
    for retain in used {
        let group = [
            Prefix::read(bits, 280 + cache.colors.len())?,
            Prefix::read(bits, 256)?,
            Prefix::read(bits, 256)?,
            Prefix::read(bits, 256)?,
            Prefix::read(bits, 40)?,
        ];
        // A sparse entropy image can reference a high index. Discard unused trees.
        groups.push(retain.then_some(group));
    }

    let count = pixel_count(width, height)?;
    let mut pixels = reserved(count)?;
    while pixels.len() < count {
        let index = pixels.len();
        let tile = if tiles == 0 {
            0
        } else {
            usize::from(indices[((index / width) >> shift) * tiles + ((index % width) >> shift)])
        };
        let [green, red, blue, alpha, distance] = groups[tile]
            .as_ref()
            .ok_or(Error::Invalid("missing VP8L prefix group"))?;
        match green.symbol(bits)? {
            literal @ 0..=255 => {
                let pixel = [
                    red.symbol(bits)? as u8,
                    literal as u8,
                    blue.symbol(bits)? as u8,
                    alpha.symbol(bits)? as u8,
                ];
                pixels.push(pixel);
                cache.insert(pixel);
            }
            length @ 256..=279 => {
                let length = expand(bits, length - 256)?;
                let prefix = distance.symbol(bits)?;
                let back = expand(bits, prefix)?;
                let back = if let Some(&(x, y)) = DISTANCE_MAP.get(back - 1) {
                    (i32::from(x) + i32::from(y) * width as i32).max(1) as usize
                } else {
                    back - 120
                };
                if back > index || length > count - index {
                    return Err(Error::Invalid("VP8L back reference is outside the image"));
                }
                for source in index - back..index - back + length {
                    let pixel = pixels[source];
                    pixels.push(pixel);
                    cache.insert(pixel);
                }
            }
            cached => pixels.push(cache.colors[cached - 280]),
        }
    }
    Ok(pixels)
}

fn expand(bits: &mut BitReader<'_>, prefix: usize) -> Result<usize> {
    if prefix < 4 {
        return Ok(prefix + 1);
    }
    let extra = (prefix - 2) >> 1;
    Ok(((2 + (prefix & 1)) << extra) + bits.read(extra as u8)? as usize + 1)
}

struct ColorCache {
    bits: u32,
    colors: Vec<Pixel>,
}

impl ColorCache {
    fn insert(&mut self, [r, g, b, a]: Pixel) {
        if self.bits != 0 {
            let hash = u32::from_be_bytes([a, r, g, b]).wrapping_mul(0x1e35_a7bd);
            self.colors[(hash >> (32 - self.bits)) as usize] = [r, g, b, a];
        }
    }
}
