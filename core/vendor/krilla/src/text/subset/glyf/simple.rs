//! Encodes unhinted quadratic outlines in the TrueType simple glyph format.

use super::{BezPath, Error, PathEl, Point};

#[derive(Default)]
pub(super) struct SimpleGlyph {
    pub(super) bytes: Vec<u8>,
    pub(super) point_count: u16,
    pub(super) contour_count: u16,
    pub(super) x_min: i16,
}

#[derive(Clone, Copy, PartialEq)]
struct ContourPoint {
    point: Point,
    on_curve: bool,
}

impl ContourPoint {
    fn on(point: Point) -> Self {
        Self {
            point,
            on_curve: true,
        }
    }

    fn off(point: Point) -> Self {
        Self {
            point,
            on_curve: false,
        }
    }
}

pub(super) fn encode(path: &BezPath, glyph: u16) -> Result<SimpleGlyph, Error> {
    let mut encoded = Contours::default();
    let mut contour = Vec::new();
    for element in path.iter() {
        match element {
            PathEl::MoveTo(p) => {
                encoded.add(&contour)?;
                contour.clear();
                contour.push(ContourPoint::on(p));
            }
            _ if contour.is_empty() => return Err(Error::Glyph(glyph)),
            PathEl::LineTo(p) => contour.push(ContourPoint::on(p)),
            PathEl::QuadTo(control, end) => {
                contour.push(ContourPoint::off(control));
                contour.push(ContourPoint::on(end));
            }
            PathEl::CurveTo(..) => return Err(Error::Glyph(glyph)),
            PathEl::ClosePath => {
                if contour.len() > 1 && contour.last() == contour.first() {
                    contour.pop();
                }
            }
        }
    }
    encoded.add(&contour)?;
    encoded.finish(path)
}

#[derive(Default)]
struct Contours {
    ends: Vec<u16>,
    flags: Vec<u8>,
    x_deltas: Vec<u8>,
    y_deltas: Vec<u8>,
    previous: (i16, i16),
}

impl Contours {
    fn add(&mut self, contour: &[ContourPoint]) -> Result<(), Error> {
        if contour.is_empty() {
            return Ok(());
        }
        if self.ends.len() == i16::MAX as usize {
            return Err(Error::Size);
        }
        for (index, item) in contour.iter().enumerate() {
            if implied(contour, index) {
                continue;
            }
            if self.flags.len() == usize::from(u16::MAX) {
                return Err(Error::Size);
            }
            let x = round(item.point.x) as i16;
            let y = round(item.point.y) as i16;
            // Coordinates are relative to the preceding encoded point, across contours.
            let x_flag = append_delta(
                x.wrapping_sub(self.previous.0),
                0x02,
                0x10,
                &mut self.x_deltas,
            );
            let y_flag = append_delta(
                y.wrapping_sub(self.previous.1),
                0x04,
                0x20,
                &mut self.y_deltas,
            );
            self.flags.push(u8::from(item.on_curve) | x_flag | y_flag);
            self.previous = (x, y);
        }
        // Each nonempty contour retains at least one explicit point.
        self.ends.push((self.flags.len() - 1) as u16);
        Ok(())
    }

    fn finish(self, path: &BezPath) -> Result<SimpleGlyph, Error> {
        if self.ends.is_empty() {
            return Ok(SimpleGlyph::default());
        }
        let count = i16::try_from(self.ends.len()).map_err(|_| Error::Size)?;
        let bounds = path.control_box();
        let x_min = round(bounds.min_x()) as i16;
        let mut bytes = Vec::new();
        for field in [
            count,
            x_min,
            round(bounds.min_y()) as i16,
            round(bounds.max_x()) as i16,
            round(bounds.max_y()) as i16,
        ] {
            bytes.extend_from_slice(&field.to_be_bytes());
        }
        for end in self.ends {
            bytes.extend_from_slice(&end.to_be_bytes());
        }
        bytes.extend_from_slice(&0_u16.to_be_bytes()); // instruction length
        for run in self.flags.chunk_by(|a, b| a == b) {
            for group in run.chunks(256) {
                if group.len() <= 2 {
                    bytes.extend_from_slice(group);
                } else {
                    bytes.extend_from_slice(&[group[0] | 0x08, (group.len() - 1) as u8]);
                }
            }
        }
        bytes.extend(self.x_deltas);
        bytes.extend(self.y_deltas);
        bytes.resize(bytes.len().next_multiple_of(2), 0);
        Ok(SimpleGlyph {
            bytes,
            point_count: self.flags.len() as u16,
            contour_count: count as u16,
            x_min,
        })
    }
}

/// OpenType rounding takes ties towards positive infinity.
fn round(value: f64) -> f64 {
    (value + 0.5).floor()
}

fn implied(contour: &[ContourPoint], index: usize) -> bool {
    let item = contour[index];
    let prev = contour[if index == 0 {
        contour.len() - 1
    } else {
        index - 1
    }];
    let next = contour[(index + 1) % contour.len()];
    if !item.on_curve || prev.on_curve || next.on_curve {
        return false;
    }
    let middle = prev.point.midpoint(next.point);
    let close = |a: f64, b: f64| {
        a == b || (a.is_finite() && b.is_finite() && (a - b).abs() <= 1e-9 * a.abs().max(b.abs()))
    };
    (close(middle.x, item.point.x) && close(middle.y, item.point.y))
        || (round(prev.point.x) + round(next.point.x) == 2.0 * round(item.point.x)
            && round(prev.point.y) + round(next.point.y) == 2.0 * round(item.point.y))
}

fn append_delta(delta: i16, short: u8, same_or_positive: u8, data: &mut Vec<u8>) -> u8 {
    match delta {
        0 => same_or_positive,
        -255..=255 => {
            data.push(delta.unsigned_abs() as u8);
            short | if delta > 0 { same_or_positive } else { 0 }
        }
        _ => {
            data.extend_from_slice(&delta.to_be_bytes());
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{encode, BezPath, Error};

    #[test]
    fn rounded_contours_keep_the_font_writer_encoding() -> Result<(), Error> {
        let mut path = BezPath::new();
        path.move_to((-0.5, -3.5));
        path.quad_to((0.5, 5.5), (1.5, 5.5));
        path.quad_to((2.5, 5.5), (12.5, -3.5));
        path.line_to((-0.5, -3.5));
        path.close_path();
        path.move_to((300.0, 100.0));
        path.line_to((301.0, 100.0));
        path.line_to((302.0, 100.0));
        path.line_to((303.0, 100.0));

        let glyph = encode(&path, 4)?;
        assert_eq!(
            (glyph.point_count, glyph.contour_count, glyph.x_min),
            (8, 2, 0)
        );
        // Complete simple glyph produced by write-fonts 0.48.1.
        assert_eq!(
            glyph.bytes,
            [
                0, 2, 0, 0, 255, 253, 1, 47, 0, 100, // contours and control bounds
                0, 3, 0, 7, 0, 0, // contour ends and no instructions
                21, 54, 50, 23, 37, 59, 2, // flags with the last three repeated
                1, 2, 10, 1, 31, 1, 1, 1, // x deltas
                3, 9, 9, 103, 0, // y deltas and even alignment
            ]
        );
        Ok(())
    }

    #[test]
    fn splits_flag_runs_and_keeps_two_trailing_flags_literal() -> Result<(), Error> {
        let mut path = BezPath::new();
        path.move_to((0.0, 0.0));
        for _ in 1..258 {
            path.line_to((0.0, 0.0));
        }
        let glyph = encode(&path, 4)?;
        assert_eq!(glyph.point_count, 258);
        assert_eq!(&glyph.bytes[14..], &[0x39, 255, 0x31, 0x31]);
        Ok(())
    }
}
