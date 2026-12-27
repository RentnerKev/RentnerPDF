//! Glyphs with contours of their own.

use super::super::numbers::short;
use super::Streams;

/// Flags of a point in `glyf`.
const ON_CURVE: u8 = 0x01;
const X_SHORT: u8 = 0x02;
const Y_SHORT: u8 = 0x04;
const REPEAT: u8 = 0x08;
/// The coordinate is positive if it is short, else it does not change.
const X_SAME_OR_POSITIVE: u8 = 0x10;
const Y_SAME_OR_POSITIVE: u8 = 0x20;
/// On the first point: the contours overlap.
const OVERLAPS: u8 = 0x40;

/// The smallest and the largest coordinates of a glyph.
struct Bounds {
    min: (i32, i32),
    max: (i32, i32),
}

impl Bounds {
    fn add(&mut self, (x, y): (i32, i32)) {
        self.min = (self.min.0.min(x), self.min.1.min(y));
        self.max = (self.max.0.max(x), self.max.1.max(y));
    }

    fn to_bytes(&self) -> Option<[u8; 8]> {
        let mut bytes = [0; 8];
        let values = [self.min.0, self.min.1, self.max.0, self.max.1];
        for (target, value) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(values) {
            *target = i16::try_from(value).ok()?.to_be_bytes();
        }
        Some(bytes)
    }
}

/// The flags of a glyph. A run of equal flags is one flag and a count.
#[derive(Default)]
struct Flags {
    bytes: Vec<u8>,
    last: Option<u8>,
    repeats: u8,
}

impl Flags {
    fn push(&mut self, flag: u8) {
        if self.last != Some(flag) || self.repeats == u8::MAX {
            self.last = Some(flag);
            self.repeats = 0;
            self.bytes.push(flag);
            return;
        }
        self.repeats += 1;
        // Two equal flags need as many bytes as a flag and a count.
        if self.repeats == 1 {
            self.bytes.push(flag);
        } else if let [.., first, second] = self.bytes.as_mut_slice() {
            (*first, *second) = (flag | REPEAT, self.repeats);
        }
    }
}

impl Streams<'_> {
    /// Appends a glyph with `contours` contours after its bounding box and
    /// returns the box around its points.
    pub(super) fn simple(
        &mut self,
        glyf: &mut Vec<u8>,
        contours: u16,
        overlaps: bool,
    ) -> Option<[u8; 8]> {
        let mut points = 0_usize;
        for _ in 0..contours {
            points += usize::from(short(&mut self.points)?);
            let end = u16::try_from(points.checked_sub(1)?).ok()?;
            glyf.extend(end.to_be_bytes());
        }

        let mut flags = Flags::default();
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        let mut position = (0_i32, 0_i32);
        let mut bounds = Bounds {
            min: (i32::MAX, i32::MAX),
            max: (i32::MIN, i32::MIN),
        };
        for point in 0..points {
            let (on_curve, x, y) = self.point()?;
            position = (position.0.checked_add(x)?, position.1.checked_add(y)?);
            bounds.add(position);
            let mut flag = if on_curve { ON_CURVE } else { 0 };
            if point == 0 && overlaps {
                flag |= OVERLAPS;
            }
            flag |= coordinate(&mut xs, x, X_SHORT, X_SAME_OR_POSITIVE)?;
            flag |= coordinate(&mut ys, y, Y_SHORT, Y_SAME_OR_POSITIVE)?;
            flags.push(flag);
        }
        self.instructions(glyf)?;
        glyf.extend(flags.bytes);
        glyf.extend(xs);
        glyf.extend(ys);
        bounds.to_bytes()
    }

    /// The next point: whether it is on the curve, and its distance from the
    /// point before it.
    fn point(&mut self) -> Option<(bool, i32, i32)> {
        let flag = self.flags.read::<u8>()?;
        let form = i32::from(flag & 0x7f);
        let mut byte = || self.glyphs.read::<u8>().map(i32::from);
        let signed = |bit: i32, value: i32| {
            if (form >> bit) & 1 != 0 {
                value
            } else {
                -value
            }
        };
        let first = byte()?;
        let (x, y) = match form {
            ..10 => (0, signed(0, ((form & 14) << 7) + first)),
            10..20 => (signed(0, (((form - 10) & 14) << 7) + first), 0),
            20..84 => {
                let form = form - 20;
                (
                    signed(0, 1 + (form & 0x30) + (first >> 4)),
                    signed(1, 1 + ((form & 0x0c) << 2) + (first & 0x0f)),
                )
            }
            84..120 => {
                let form = form - 84;
                (
                    signed(0, 1 + ((form / 12) << 8) + first),
                    signed(1, 1 + (((form % 12) >> 2) << 8) + byte()?),
                )
            }
            120..124 => {
                let second = byte()?;
                (
                    signed(0, (first << 4) + (second >> 4)),
                    signed(1, ((second & 0x0f) << 8) + byte()?),
                )
            }
            _ => (
                signed(0, (first << 8) + byte()?),
                signed(1, (byte()? << 8) + byte()?),
            ),
        };
        Some((flag & 0x80 == 0, x, y))
    }
}

/// Appends the distance to `bytes` and returns the flags that say how.
fn coordinate(bytes: &mut Vec<u8>, distance: i32, short: u8, same_or_positive: u8) -> Option<u8> {
    if distance == 0 {
        return Some(same_or_positive);
    }
    if let Ok(size) = u8::try_from(distance.unsigned_abs()) {
        bytes.push(size);
        return Some(if distance > 0 {
            short | same_or_positive
        } else {
            short
        });
    }
    bytes.extend(i16::try_from(distance).ok()?.to_be_bytes());
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::{Flags, OVERLAPS, Streams, coordinate};
    use crate::fonts::sfnt::read::Cursor;

    fn streams<'a>(points: &'a [u8], flags: &'a [u8], glyphs: &'a [u8]) -> Streams<'a> {
        let empty = Cursor::new(&[]);
        Streams {
            contours: empty,
            points: Cursor::new(points),
            flags: Cursor::new(flags),
            glyphs: Cursor::new(glyphs),
            composites: empty,
            boxes: empty,
            instructions: empty,
        }
    }

    #[test]
    fn distances_come_in_all_forms_of_the_format() {
        for (flag, bytes, point) in [
            // Only up or down, only left or right.
            (0, &[5][..], (true, 0, -5)),
            (9, &[0xff], (true, 0, 1279)),
            (0x80 | 11, &[7], (false, 7, 0)),
            (18, &[1], (true, -1025, 0)),
            // Two coordinates in one, two, three and four bytes.
            (20, &[0x00], (true, -1, -1)),
            (83, &[0xff], (true, 64, 64)),
            (84, &[0, 0], (true, -1, -1)),
            (84 + 12 + 4 + 1, &[2, 3], (true, 259, -260)),
            (119, &[0xff, 0xff], (true, 768, 768)),
            (122, &[0xab, 0xcd, 0xef], (true, -0xabc, 0xdef)),
            (127, &[0x12, 0x34, 0x01, 0x00], (true, 0x1234, 0x100)),
        ] {
            let mut streams = streams(&[], std::slice::from_ref(&flag), bytes);
            assert_eq!(streams.point(), Some(point), "{flag}");
            assert!(!streams.glyphs.has_remaining(), "{flag}");
        }
        assert_eq!(streams(&[], &[84], &[0]).point(), None);
    }

    #[test]
    fn a_glyph_gets_its_bounding_box_and_the_overlap_flag() {
        // A triangle: right 10, up 20, no instructions.
        let mut streams = streams(&[3], &[1, 11, 1], &[0, 10, 20, 0]);
        let mut glyf = Vec::new();
        let bounds = streams.simple(&mut glyf, 1, true);
        assert_eq!(bounds, Some([0, 0, 0, 0, 0, 10, 0, 20]));
        let flags = [0x31 | OVERLAPS, 0x33, 0x35];
        assert_eq!(glyf, [&[0, 2, 0, 0][..], &flags, &[10, 20]].concat());
    }

    #[test]
    fn runs_of_flags_are_counted() {
        for (count, expected) in [
            (1, vec![1]),
            (2, vec![1, 1]),
            (3, vec![9, 2]),
            (256, vec![9, 255]),
            (257, vec![9, 255, 1]),
        ] {
            let mut flags = Flags::default();
            (0..count).for_each(|_| flags.push(1));
            assert_eq!(flags.bytes, expected, "{count}");
        }
    }

    #[test]
    fn distances_that_do_not_fit_are_refused() {
        let mut bytes = Vec::new();
        assert_eq!(coordinate(&mut bytes, -32_768, 2, 16), Some(0));
        assert_eq!(bytes, [0x80, 0]);
        assert_eq!(coordinate(&mut bytes, 32_768, 2, 16), None);
    }
}
