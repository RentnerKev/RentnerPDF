//! Blurred boxes, drawn in shades of grey for the masks of soft shadows.
//!
//! PDF has no blur. A lattice-form Gouraud mesh (ISO 32000-1, 8.7.4.5.6)
//! stays smooth at every zoom level, needs a few hundred bytes for every
//! size and is allowed in PDF/A-2 and later. An image of the blur would show
//! its pixels.
//!
//! The columns and rows of the mesh are close to each other where the blur is,
//! with one large cell in the middle of the box. They are parallel to the
//! sides, because viewers round slanted lines to whole pixels. One mesh has
//! all of the box: Firefox repeats the last column of a mesh at its other
//! side, which only stays invisible where the shadow has ended.
//!
//! Corners that are large compared to the blur would need too many of them.
//! There, the blur only depends on the distance from the edge, and shapes
//! inside of each other show it.

use std::hash::{Hash, Hasher};

use super::quantize;
use crate::deflate::encode_zlib;
use crate::geometry::BezPath;
use crate::geometry::matrix::Bounds;
use crate::pdf::color::luma;
use crate::pdf::num::NormalizedF32;
use crate::pdf::paint::{Fill, FillRule};
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::surface::Surface;
use crate::pdf::writer::{Finish, Name, Ref};
use crate::shadow::{BlurredBox, REACH, normal_deviations};

/// The distance of columns and rows in standard deviations. Between them,
/// the values are off by about a hundredth.
const STEP: f32 = 0.6;
/// The vertices of a mesh at most, unless shapes cannot stand in for it.
const MAX_VERTICES: usize = 4_000;
/// The vertices of every mesh at most.
const VERTEX_LIMIT: usize = 12_000;
/// From this radius in standard deviations, shapes can stand in for a mesh.
const MIN_SHAPE_RADIUS: f32 = 8.0;
/// The number of shapes.
const SHAPES: u8 = 32;

/// Fills `area` with the strength of a blurred box from the origin: white is
/// all of it. With `inverse`, white is what the box leaves.
pub(super) fn draw(surface: &mut Surface<'_>, shape: BlurredBox, inverse: bool, area: Bounds) {
    if inverse {
        draw_path(surface, &area.path(), 1.0);
    }
    let mesh = Mesh { shape, inverse };
    if mesh.vertices() > MAX_VERTICES && has_large_corners(&shape) {
        draw_shapes(surface, shape, inverse);
    } else {
        surface.draw_shading(&mesh);
    }
}

/// Whether shapes can stand in for a mesh.
fn has_large_corners(shape: &BlurredBox) -> bool {
    let min = MIN_SHAPE_RADIUS * shape.deviation;
    shape.radii.iter().all(|(x, y)| x.min(*y) >= min)
}

/// Shapes from the outside to the inside, each a bit stronger.
fn draw_shapes(surface: &mut Surface<'_>, shape: BlurredBox, inverse: bool) {
    let share = |index: f32| index / f32::from(SHAPES);
    for index in 1..SHAPES {
        let distance = -normal_deviations(share(f32::from(index))) * shape.deviation;
        // The strength in the middle between this shape and the next.
        let strength = if index + 1 == SHAPES {
            1.0
        } else {
            share(f32::from(index) + 0.5)
        };
        let path = shape.outline(f64::from(distance));
        draw_path(
            surface,
            &path,
            if inverse { 1.0 - strength } else { strength },
        );
    }
}

fn draw_path(surface: &mut Surface<'_>, path: &BezPath, value: f32) {
    let grey = luma::Color::from_share(value);
    surface.set_fill(Some(Fill {
        paint: grey.into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::NonZero,
    }));
    surface.draw_path(path);
}

/// A blurred box as a mesh.
#[derive(Debug, Clone, Copy)]
struct Mesh {
    shape: BlurredBox,
    inverse: bool,
}

impl Hash for Mesh {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let BlurredBox {
            width,
            height,
            radii,
            deviation,
        } = self.shape;
        for length in [width, height, deviation] {
            length.to_bits().hash(state);
        }
        for (x, y) in radii {
            (x.to_bits(), y.to_bits()).hash(state);
        }
        self.inverse.hash(state);
    }
}

impl Cacheable for Mesh {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let (columns, rows) = self.lines();
        let data = self.encode(&columns, &rows);
        let row_bytes = columns.len() * VERTEX_BYTES;
        let int = |value| i32::try_from(value).unwrap_or(i32::MAX);
        let space = ser.register_color_space(luma::color_space(ser.settings.no_device_cs));
        let mut chunk = ser.new_chunk();
        let filtered = ser.filter_stream_png(&data, 1, 8, int(row_bytes));
        let mut shading = chunk.stream(root, filtered.data());
        filtered.write_filters(&mut shading);
        shading.pair(Name(b"ShadingType"), 5);
        space.write(shading.insert(Name(b"ColorSpace")));
        shading.pair(Name(b"BitsPerCoordinate"), 16);
        shading.pair(Name(b"BitsPerComponent"), 8);
        shading.pair(Name(b"VerticesPerRow"), int(columns.len()));
        let decode = [range(&columns), range(&rows), [0.0, 1.0]];
        shading
            .insert(Name(b"Decode"))
            .array()
            .items(decode.into_iter().flatten());
        shading.finish();
        ser.chunk(Section::ShadingFunctionStreams).extend(&chunk);
    }
}

/// Two coordinates of 16 bits and a value of 8 bits.
const VERTEX_BYTES: usize = 5;

/// The first and the last one of the lines.
fn range(lines: &[f32]) -> [f32; 2] {
    let first = lines.first().copied().unwrap_or(0.0);
    [first, lines.last().copied().unwrap_or(first)]
}

impl Mesh {
    /// The columns and rows with a distance of `steps` standard deviations.
    fn lines_with(&self, steps: (f32, f32)) -> (Vec<f32>, Vec<f32>) {
        let BlurredBox {
            width,
            height,
            radii: [top_left, top_right, bottom_right, bottom_left],
            deviation,
        } = self.shape;
        let left = top_left.0.max(bottom_left.0);
        let right = top_right.0.max(bottom_right.0);
        let top = top_left.1.max(top_right.1);
        let bottom = bottom_left.1.max(bottom_right.1);
        (
            lines(width, left, right, deviation, steps.0),
            lines(height, top, bottom, deviation, steps.1),
        )
    }

    fn vertices(&self) -> usize {
        let (columns, rows) = self.lines_with((STEP, STEP));
        columns.len() * rows.len()
    }

    fn lines(&self) -> (Vec<f32>, Vec<f32>) {
        let mut steps = (STEP, STEP);
        loop {
            let (columns, rows) = self.lines_with(steps);
            if columns.len() * rows.len() <= VERTEX_LIMIT {
                return (columns, rows);
            }
            // The long side of a corner has the gentle slope.
            if columns.len() > rows.len() {
                steps.0 *= 1.25;
            } else {
                steps.1 *= 1.25;
            }
        }
    }

    /// The compressed vertices, with every row as the difference to the row
    /// before.
    fn encode(&self, columns: &[f32], rows: &[f32]) -> Vec<u8> {
        /// The PNG filter with this meaning.
        const UP: u8 = 2;
        let (x_range, y_range) = (range(columns), range(rows));
        let mut previous = vec![0; columns.len() * VERTEX_BYTES];
        let mut data = Vec::new();
        for &y in rows {
            let row = self.shape.row(y);
            let [y0, y1] = quantize(f64::from(y), y_range);
            let vertex = |&x: &f32| {
                let [x0, x1] = quantize(f64::from(x), x_range);
                [x0, x1, y0, y1, grey(self.value(row.at(x)))]
            };
            let bytes: Vec<u8> = columns.iter().flat_map(vertex).collect();
            data.push(UP);
            let differences = bytes.iter().zip(&previous);
            data.extend(differences.map(|(byte, above)| byte.wrapping_sub(*above)));
            previous = bytes;
        }
        encode_zlib(&data)
    }

    fn value(&self, share: f32) -> f32 {
        if self.inverse { 1.0 - share } else { share }
    }
}

fn grey(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The lines across a side between two corners with the radii `start` and
/// `end`.
fn lines(length: f32, start: f32, end: f32, deviation: f32, step: f32) -> Vec<f32> {
    let reach = REACH * deviation;
    let (first, last) = (-reach, length + reach);
    // Between the two, nothing changes.
    let (start, end) = (start + reach, length - end - reach);
    let mut lines = Vec::new();
    let mut add = |from: f32, to: f32| {
        // Enough to reach the limit of a mesh; more would only cost time.
        let count = ((to - from) / (step * deviation)).ceil();
        let count = count.clamp(1.0, VERTEX_LIMIT as f32);
        lines.extend(
            (0..=count as u16).map(|index| from + (to - from) * (f32::from(index) / count)),
        );
    };
    if start < end {
        add(first, start);
        add(end, last);
    } else {
        add(first, last);
    }
    lines
}

#[cfg(test)]
mod tests;
