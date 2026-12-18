//! The `loca` and `glyf` tables: TrueType glyph data, read as `read-fonts`
//! reads it.

use super::ReadError;
use super::fixed::Point;
use super::read::{Cursor, field, read};

/// The `loca` table: the offsets of the glyphs in `glyf`.
#[derive(Clone, Copy)]
pub(crate) struct Loca<'a> {
    data: &'a [u8],
    long: bool,
}

impl<'a> Loca<'a> {
    /// The table, whose size must be a multiple of its offset size.
    pub(crate) fn read(data: &'a [u8], long: bool) -> Result<Self, ReadError> {
        let size = if long { 4 } else { 2 };
        if !data.len().is_multiple_of(size) {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self { data, long })
    }

    /// The offset at `index` in bytes; short offsets are stored halved.
    fn get(&self, index: usize) -> Option<u32> {
        if self.long {
            read::<u32>(self.data, index.checked_mul(4)?)
        } else {
            read::<u16>(self.data, index.checked_mul(2)?).map(|offset| u32::from(offset) * 2)
        }
    }

    /// The glyph `glyph` of `glyf`: `None` for a glyph without data, an
    /// error if its offsets or its header lie outside the tables.
    pub(crate) fn glyph(&self, glyph: u32, glyf: &'a [u8]) -> Result<Option<Glyph<'a>>, ReadError> {
        let index = glyph as usize;
        let start = self.get(index).ok_or(ReadError::OutOfBounds)?;
        let end = self
            .get(index.wrapping_add(1))
            .ok_or(ReadError::OutOfBounds)?;
        if start == end {
            return Ok(None);
        }
        let data = glyf
            .get(start as usize..end as usize)
            .ok_or(ReadError::OutOfBounds)?;
        Glyph::read(data).map(Some)
    }
}

/// A glyph of `glyf`.
#[derive(Clone, Copy)]
pub(crate) enum Glyph<'a> {
    Simple(SimpleGlyph<'a>),
    Composite(CompositeGlyph<'a>),
}

impl<'a> Glyph<'a> {
    fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        let contours: i16 = read(data, 0).ok_or(ReadError::OutOfBounds)?;
        if contours >= 0 {
            // numberOfContours, the box and instructionLength.
            if data.len() < 12 {
                return Err(ReadError::OutOfBounds);
            }
            Ok(Self::Simple(SimpleGlyph(data)))
        } else {
            // numberOfContours and the box.
            if data.len() < 10 {
                return Err(ReadError::OutOfBounds);
            }
            Ok(Self::Composite(CompositeGlyph(data)))
        }
    }

    fn data(&self) -> &'a [u8] {
        match self {
            Self::Simple(glyph) => glyph.0,
            Self::Composite(glyph) => glyph.0,
        }
    }

    /// Whether the glyph has neither contours nor components.
    pub(crate) fn is_empty(&self) -> bool {
        matches!(self, Self::Simple(glyph) if field::<i16>(glyph.0, 0) == 0)
    }

    /// The bounding box: x minimum, x maximum, y minimum and y maximum.
    pub(crate) fn bounds(&self) -> [i16; 4] {
        let data = self.data();
        [
            field(data, 2),
            field(data, 6),
            field(data, 4),
            field(data, 8),
        ]
    }
}

/// A glyph of contours.
#[derive(Clone, Copy)]
pub(crate) struct SimpleGlyph<'a>(&'a [u8]);

impl<'a> SimpleGlyph<'a> {
    fn contour_count(&self) -> usize {
        // Read as an unsigned count, as the size of the end point array.
        usize::from(field::<u16>(self.0, 0))
    }

    /// The end point of each contour: all of them, or none if they do not
    /// fit the glyph.
    pub(crate) fn end_points(self) -> impl ExactSizeIterator<Item = u16> + 'a {
        let count = self.contour_count();
        self.0
            .get(10..10 + count * 2)
            .unwrap_or_default()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
    }

    /// The number of points: the last end point plus 1.
    pub(crate) fn point_count(&self) -> usize {
        self.end_points()
            .last()
            .map_or(0, |last| usize::from(last) + 1)
    }

    pub(crate) fn instructions(&self) -> &'a [u8] {
        let mut cursor = Cursor::new(self.0);
        cursor.advance(10 + self.contour_count() * 2);
        cursor
            .read::<u16>()
            .and_then(|length| cursor.read_bytes(usize::from(length)))
            .unwrap_or_default()
    }

    /// The flags and coordinates after the instructions.
    fn point_data(&self) -> &'a [u8] {
        let length_at = 10 + self.contour_count() * 2;
        let instruction_length: u16 = read(self.0, length_at).unwrap_or_default();
        let start = length_at + 2 + usize::from(instruction_length);
        self.0.get(start..).unwrap_or_default()
    }

    /// Reads the points into `points` and their flags into `flags`, both of
    /// [`SimpleGlyph::point_count`] items, as `read-fonts`' (without its
    /// `spec_next` feature) `read_points_fast`: the flags keep only the
    /// on-curve bit, so the cubic flag is ignored, and flags that the data
    /// does not hold keep what the buffer had.
    pub(crate) fn read_points(
        &self,
        points: &mut [Point<i32>],
        flags: &mut [u8],
    ) -> Result<(), ReadError> {
        let count = self.point_count();
        if points.len() != count || flags.len() != count {
            return Err(ReadError::OutOfBounds);
        }
        if count == 0 {
            return Ok(());
        }
        let data = self.point_data();
        let mut flag_bytes = data.iter().copied();
        let mut read_flag_bytes = 0;
        let mut i = 0;
        while let Some(flag) = flag_bytes.next() {
            read_flag_bytes += 1;
            if flag & REPEAT_FLAG != 0 {
                let repeat = flag_bytes.next().ok_or(ReadError::OutOfBounds)?;
                let repeat = (usize::from(repeat) + 1).min(count - i);
                read_flag_bytes += 1;
                for slot in flags.get_mut(i..i + repeat).unwrap_or_default() {
                    *slot = flag;
                }
                i += repeat;
            } else {
                if let Some(slot) = flags.get_mut(i) {
                    *slot = flag;
                }
                i += 1;
            }
            if i == count {
                break;
            }
        }
        let mut cursor = Cursor::new(data);
        cursor.advance(read_flag_bytes);
        let mut x = 0i32;
        for (&flag, point) in flags.iter().zip(points.iter_mut()) {
            let delta = coordinate_delta(&mut cursor, flag, X_SHORT_VECTOR, X_SAME_OR_POSITIVE)?;
            x = x.wrapping_add(delta);
            point.x = x;
        }
        let mut y = 0i32;
        for (flag, point) in flags.iter_mut().zip(points.iter_mut()) {
            let delta = coordinate_delta(&mut cursor, *flag, Y_SHORT_VECTOR, Y_SAME_OR_POSITIVE)?;
            y = y.wrapping_add(delta);
            point.y = y;
            *flag &= ON_CURVE;
        }
        Ok(())
    }
}

/// The on-curve bit of point flags.
pub(crate) const ON_CURVE: u8 = 0x01;
const X_SHORT_VECTOR: u8 = 0x02;
const Y_SHORT_VECTOR: u8 = 0x04;
const REPEAT_FLAG: u8 = 0x08;
const X_SAME_OR_POSITIVE: u8 = 0x10;
const Y_SAME_OR_POSITIVE: u8 = 0x20;

/// The change of a coordinate that `flag` encodes with the short and the
/// same-or-positive bit of its axis.
fn coordinate_delta(
    cursor: &mut Cursor<'_>,
    flag: u8,
    short: u8,
    same_or_positive: u8,
) -> Result<i32, ReadError> {
    Ok(if flag & short != 0 {
        let delta = i32::from(cursor.read::<u8>().ok_or(ReadError::OutOfBounds)?);
        if flag & same_or_positive != 0 {
            delta
        } else {
            -delta
        }
    } else if flag & same_or_positive == 0 {
        i32::from(cursor.read::<i16>().ok_or(ReadError::OutOfBounds)?)
    } else {
        0
    })
}

/// A glyph of transformed components.
#[derive(Clone, Copy)]
pub(crate) struct CompositeGlyph<'a>(&'a [u8]);

/// The component flags.
const ARG_1_AND_2_ARE_WORDS: u16 = 0x0001;
const ARGS_ARE_XY_VALUES: u16 = 0x0002;
pub(crate) const WE_HAVE_A_SCALE: u16 = 0x0008;
const MORE_COMPONENTS: u16 = 0x0020;
const WE_HAVE_INSTRUCTIONS: u16 = 0x0100;
pub(crate) const ROUND_XY_TO_GRID: u16 = 0x0004;
pub(crate) const WE_HAVE_AN_X_AND_Y_SCALE: u16 = 0x0040;
pub(crate) const WE_HAVE_A_TWO_BY_TWO: u16 = 0x0080;
pub(crate) const USE_MY_METRICS: u16 = 0x0200;
pub(crate) const SCALED_COMPONENT_OFFSET: u16 = 0x0800;
pub(crate) const UNSCALED_COMPONENT_OFFSET: u16 = 0x1000;

/// How a component is placed.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Anchor {
    /// Moved by an offset.
    Offset { x: i16, y: i16 },
    /// Moved so that its point `component` meets point `base` of the glyph
    /// so far.
    Point { base: u16, component: u16 },
}

/// A component of a composite glyph.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Component {
    pub(crate) flags: u16,
    pub(crate) glyph: u16,
    pub(crate) anchor: Anchor,
    /// The 2.14 transform: xx, yx, xy and yy.
    pub(crate) transform: [i16; 4],
}

impl<'a> CompositeGlyph<'a> {
    fn component_data(&self) -> &'a [u8] {
        self.0.get(10..).unwrap_or_default()
    }

    /// The components, up to the first that does not fit the glyph.
    pub(crate) fn components(self) -> impl Iterator<Item = Component> + 'a {
        let mut cursor = Cursor::new(self.component_data());
        let mut done = false;
        std::iter::from_fn(move || {
            if done {
                return None;
            }
            let flags = cursor.read::<u16>()?;
            let glyph = cursor.read::<u16>()?;
            let words = flags & ARG_1_AND_2_ARE_WORDS != 0;
            let anchor = match (flags & ARGS_ARE_XY_VALUES != 0, words) {
                (true, true) => Anchor::Offset {
                    x: cursor.read()?,
                    y: cursor.read()?,
                },
                (true, false) => Anchor::Offset {
                    x: i16::from(cursor.read::<i8>()?),
                    y: i16::from(cursor.read::<i8>()?),
                },
                (false, true) => Anchor::Point {
                    base: cursor.read()?,
                    component: cursor.read()?,
                },
                (false, false) => Anchor::Point {
                    base: u16::from(cursor.read::<u8>()?),
                    component: u16::from(cursor.read::<u8>()?),
                },
            };
            let mut transform = [0x4000, 0, 0, 0x4000];
            if flags & WE_HAVE_A_SCALE != 0 {
                transform[0] = cursor.read()?;
                transform[3] = transform[0];
            } else if flags & WE_HAVE_AN_X_AND_Y_SCALE != 0 {
                transform[0] = cursor.read()?;
                transform[3] = cursor.read()?;
            } else if flags & WE_HAVE_A_TWO_BY_TWO != 0 {
                transform[0] = cursor.read()?;
                transform[1] = cursor.read()?;
                transform[2] = cursor.read()?;
                transform[3] = cursor.read()?;
            }
            done = flags & MORE_COMPONENTS == 0;
            Some(Component {
                flags,
                glyph,
                anchor,
                transform,
            })
        })
    }

    pub(crate) fn instructions(&self) -> &'a [u8] {
        let mut components = self.component_glyphs();
        let mut has_instructions = false;
        for (_, flags) in &mut components {
            has_instructions |= flags & WE_HAVE_INSTRUCTIONS != 0;
        }
        if !has_instructions || !components.done {
            return &[];
        }
        components
            .cursor
            .read::<u16>()
            .and_then(|count| components.cursor.read_bytes(usize::from(count)))
            .unwrap_or_default()
    }

    /// The glyph id and flags of the components, without reading their
    /// arguments and transforms.
    pub(crate) fn component_glyphs(&self) -> ComponentGlyphs<'a> {
        ComponentGlyphs {
            cursor: Cursor::new(self.component_data()),
            done: false,
        }
    }
}

/// The glyph ids and flags of the components of a composite glyph.
pub(crate) struct ComponentGlyphs<'a> {
    cursor: Cursor<'a>,
    done: bool,
}

impl Iterator for ComponentGlyphs<'_> {
    type Item = (u16, u16);

    fn next(&mut self) -> Option<(u16, u16)> {
        if self.done {
            return None;
        }
        let flags = self.cursor.read::<u16>()?;
        let glyph = self.cursor.read::<u16>()?;
        self.cursor.advance(if flags & ARG_1_AND_2_ARE_WORDS != 0 {
            4
        } else {
            2
        });
        if flags & WE_HAVE_A_SCALE != 0 {
            self.cursor.advance(2);
        } else if flags & WE_HAVE_AN_X_AND_Y_SCALE != 0 {
            self.cursor.advance(4);
        } else if flags & WE_HAVE_A_TWO_BY_TWO != 0 {
            self.cursor.advance(8);
        }
        self.done = flags & MORE_COMPONENTS == 0;
        Some((glyph, flags))
    }
}
