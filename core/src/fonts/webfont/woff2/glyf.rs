//! Rebuilds `glyf` and `loca` from their WOFF2 form: seven streams with the
//! parts of the glyphs, and bits for the bounding boxes that are stored.

mod simple;

use super::super::UnpackError;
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

/// The start of the table.
struct Header<'a> {
    glyphs: usize,
    long_offsets: bool,
    stored_boxes: Bits<'a>,
    overlaps: Bits<'a>,
}

/// Both tables. `glyf` must not have more than `limit` bytes.
///
/// The glyphs start at even positions, as a subset in a PDF has them. The
/// alignment of the original font is lost: packers change it first.
pub(super) fn unpack(data: &[u8], limit: usize) -> Result<Glyphs, UnpackError> {
    let (header, mut streams) = read_header(data).ok_or(UnpackError::Damaged)?;
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for glyph in 0..header.glyphs {
        add_offset(&mut loca, glyf.len(), header.long_offsets)?;
        let stored_box = header.stored_boxes.get(glyph);
        streams
            .glyph(&mut glyf, stored_box, header.overlaps.get(glyph))
            .ok_or(UnpackError::Damaged)?;
        glyf.resize(glyf.len().next_multiple_of(2), 0);
        if glyf.len() > limit {
            return Err(UnpackError::TooLarge(glyf.len() as u64));
        }
    }
    add_offset(&mut loca, glyf.len(), header.long_offsets)?;
    Ok(Glyphs { glyf, loca })
}

fn read_header(data: &[u8]) -> Option<(Header<'_>, Streams<'_>)> {
    let options = read::<u16>(data, 2)?;
    let glyphs = usize::from(read::<u16>(data, 4)?);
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
    let header = Header {
        glyphs,
        long_offsets,
        stored_boxes: Bits(streams.boxes.read_bytes(glyphs.div_ceil(32) * 4)?),
        overlaps: if options & HAS_OVERLAP_BITS != 0 {
            Bits(content.read_bytes(glyphs.div_ceil(8))?)
        } else {
            Bits(&[])
        },
    };
    Some((header, streams))
}

/// Appends an even position to `loca`.
fn add_offset(loca: &mut Vec<u8>, position: usize, long: bool) -> Result<(), UnpackError> {
    if long {
        let offset = u32::try_from(position).map_err(|_| UnpackError::Damaged)?;
        loca.extend(offset.to_be_bytes());
    } else {
        let offset = u16::try_from(position / 2).map_err(|_| UnpackError::Damaged)?;
        loca.extend(offset.to_be_bytes());
    }
    Ok(())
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
