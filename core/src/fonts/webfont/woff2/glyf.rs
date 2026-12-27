//! Rebuilds `glyf` and `loca` from their WOFF2 form: seven streams with the
//! parts of the glyphs, and bits for the bounding boxes that are stored.

mod simple;

use super::numbers::short;
use crate::fonts::sfnt::read::{Cursor, read};

const HEADER_SIZE: usize = 36;
const HAS_OVERLAP_BITS: u16 = 1;

/// Flags of a component of a composite glyph.
const WORD_ARGUMENTS: u16 = 0x0001;
const SCALE: u16 = 0x0008;
const MORE_COMPONENTS: u16 = 0x0020;
const TWO_SCALES: u16 = 0x0040;
const TWO_BY_TWO: u16 = 0x0080;
const INSTRUCTIONS: u16 = 0x0100;

pub(super) struct Glyphs {
    pub(super) glyf: Vec<u8>,
    pub(super) loca: Vec<u8>,
}

/// The rest of every stream.
struct Streams<'a> {
    contours: Cursor<'a>,
    points: Cursor<'a>,
    flags: Cursor<'a>,
    glyphs: Cursor<'a>,
    composites: Cursor<'a>,
    boxes: Cursor<'a>,
    instructions: Cursor<'a>,
}

/// One bit per glyph, the highest bit of a byte first.
struct Bits<'a>(&'a [u8]);

impl Bits<'_> {
    fn get(&self, glyph: usize) -> bool {
        self.0
            .get(glyph / 8)
            .is_some_and(|byte| byte & (0x80 >> (glyph % 8)) != 0)
    }
}

/// Both tables. `size` is the size that `glyf` had in the font before it was
/// packed; the rebuilt table must not have more than `limit` bytes.
pub(super) fn unpack(data: &[u8], size: usize, limit: usize) -> Option<Glyphs> {
    let options = read::<u16>(data, 2)?;
    let count = usize::from(read::<u16>(data, 4)?);
    let long_offsets = match read::<u16>(data, 6)? {
        0 => false,
        1 => true,
        _ => return None,
    };
    let mut content = Cursor::new(data);
    content.advance(HEADER_SIZE);
    let mut stream = |index: usize| {
        let size = read::<u32>(data, 8 + index * 4)?;
        content.read_bytes(size as usize)
    };
    let mut streams = Streams {
        contours: Cursor::new(stream(0)?),
        points: Cursor::new(stream(1)?),
        flags: Cursor::new(stream(2)?),
        glyphs: Cursor::new(stream(3)?),
        composites: Cursor::new(stream(4)?),
        boxes: Cursor::new(stream(5)?),
        instructions: Cursor::new(stream(6)?),
    };
    let stored_boxes = Bits(streams.boxes.read_bytes(count.div_ceil(32) * 4)?);
    let overlaps = if options & HAS_OVERLAP_BITS != 0 {
        Bits(content.read_bytes(count.div_ceil(8))?)
    } else {
        Bits(&[])
    };

    let mut glyf = Vec::new();
    let mut ends = Vec::with_capacity(count);
    for glyph in 0..count {
        streams.glyph(&mut glyf, stored_boxes.get(glyph), overlaps.get(glyph))?;
        if glyf.len() > limit {
            return None;
        }
        ends.push(glyf.len());
    }
    align(&glyf, &ends, size, limit, long_offsets)
}

impl<'a> Streams<'a> {
    /// Appends the next glyph; one without contours has no data.
    fn glyph(&mut self, glyf: &mut Vec<u8>, stored_box: bool, overlaps: bool) -> Option<()> {
        let contours = self.contours.read::<i16>()?;
        if contours == 0 {
            return (!stored_box).then_some(());
        }
        let start = glyf.len();
        glyf.extend(contours.to_be_bytes());
        let stored = match stored_box {
            true => self.boxes.read_bytes(8)?,
            false => &[0; 8],
        };
        glyf.extend(stored);
        match contours {
            // A box of components is always stored.
            -1 if stored_box => self.composite(glyf),
            1.. => {
                let bounds = self.simple(glyf, contours.unsigned_abs(), overlaps)?;
                if !stored_box {
                    glyf.get_mut(start + 2..start + 10)?
                        .copy_from_slice(&bounds);
                }
                Some(())
            }
            _ => None,
        }
    }

    fn composite(&mut self, glyf: &mut Vec<u8>) -> Option<()> {
        let mut instructions = false;
        loop {
            let mut component = self.composites;
            let flags = component.read::<u16>()?;
            let arguments = if flags & WORD_ARGUMENTS != 0 { 4 } else { 2 };
            let scales = if flags & SCALE != 0 {
                2
            } else if flags & TWO_SCALES != 0 {
                4
            } else if flags & TWO_BY_TWO != 0 {
                8
            } else {
                0
            };
            // The flags and the glyph, then what the flags say.
            glyf.extend(self.composites.read_bytes(4 + arguments + scales)?);
            instructions |= flags & INSTRUCTIONS != 0;
            if flags & MORE_COMPONENTS == 0 {
                break;
            }
        }
        if instructions {
            self.instructions(glyf)?;
        }
        Some(())
    }

    /// Appends the length of a glyph's instructions and the instructions.
    fn instructions(&mut self, glyf: &mut Vec<u8>) -> Option<()> {
        let length = short(&mut self.glyphs)?;
        glyf.extend(length.to_be_bytes());
        glyf.extend(self.instructions.read_bytes(usize::from(length))?);
        Some(())
    }
}

/// Aligns the glyphs, which end at `ends`, and writes their offsets. WOFF2
/// does not store the alignment, but the size of the table tells it. Another
/// size comes from glyphs that the font stored in a longer form; two bytes
/// then suit both kinds of offsets.
fn align(
    glyphs: &[u8],
    ends: &[usize],
    size: usize,
    limit: usize,
    long_offsets: bool,
) -> Option<Glyphs> {
    let lengths = || {
        let starts = std::iter::once(0).chain(ends.iter().copied());
        starts.zip(ends).map(|(start, end)| end - start)
    };
    let aligned_size = |alignment: usize| -> usize {
        lengths()
            .map(|length| length.next_multiple_of(alignment))
            .sum()
    };
    let alignments: &[usize] = if long_offsets { &[4, 2, 1] } else { &[4, 2] };
    let alignment = alignments
        .iter()
        .copied()
        .find(|&alignment| aligned_size(alignment) == size)
        .unwrap_or(2);
    let size = aligned_size(alignment);
    if size > limit {
        return None;
    }

    let mut glyf = Vec::with_capacity(size);
    let mut loca = Vec::with_capacity((ends.len() + 1) * if long_offsets { 4 } else { 2 });
    let mut offset = |position: usize| -> Option<()> {
        if long_offsets {
            loca.extend(u32::try_from(position).ok()?.to_be_bytes());
        } else {
            loca.extend(u16::try_from(position / 2).ok()?.to_be_bytes());
        }
        Some(())
    };
    let mut rest = glyphs;
    offset(0)?;
    for length in lengths() {
        let (glyph, after) = rest.split_at_checked(length)?;
        rest = after;
        glyf.extend_from_slice(glyph);
        glyf.resize(glyf.len().next_multiple_of(alignment), 0);
        offset(glyf.len())?;
    }
    Some(Glyphs { glyf, loca })
}
