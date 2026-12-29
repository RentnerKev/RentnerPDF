//! Little-endian output of the draw list: variable-length integers for counts
//! and deltas, `f32` for free geometry.

use crate::display::Fill;
use crate::geometry::{Affine, BezPath, PathEl, Point};

/// The operations of a page or graphic. Every push ends with a [`op::POP`].
pub(super) mod op {
    pub(in crate::preview) const RECT: u8 = 1;
    pub(in crate::preview) const FILL: u8 = 2;
    pub(in crate::preview) const STROKE: u8 = 3;
    pub(in crate::preview) const GLYPHS: u8 = 4;
    pub(in crate::preview) const PUSH_CLIP: u8 = 5;
    pub(in crate::preview) const PUSH_TRANSFORM: u8 = 6;
    pub(in crate::preview) const PUSH_OPACITY: u8 = 7;
    pub(in crate::preview) const POP: u8 = 8;
    pub(in crate::preview) const RESOURCE: u8 = 9;
    pub(in crate::preview) const FILL_GRADIENT: u8 = 10;
    pub(in crate::preview) const STROKE_GRADIENT: u8 = 11;
    /// What the operations in the block cover is the alpha mask.
    pub(in crate::preview) const PUSH_MASK: u8 = 12;
    /// An image file inside of a graphic.
    pub(in crate::preview) const PICTURE: u8 = 13;
    /// An isolated group with a blend mode.
    pub(in crate::preview) const PUSH_LAYER: u8 = 14;
    pub(in crate::preview) const SHADOW: u8 = 15;
    /// A resource repeated over a rectangle.
    pub(in crate::preview) const TILES: u8 = 16;
}

#[derive(Default)]
pub(super) struct Sink(Vec<u8>);

impl Sink {
    pub(super) fn bytes(&self) -> &[u8] {
        &self.0
    }

    pub(super) fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    pub(super) fn raw(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    /// Bytes after their length.
    pub(super) fn block(&mut self, bytes: &[u8]) {
        self.count(bytes.len());
        self.raw(bytes);
    }

    pub(super) fn u8(&mut self, value: u8) {
        self.0.push(value);
    }

    pub(super) fn f32(&mut self, value: f32) {
        self.raw(&value.to_le_bytes());
    }

    pub(super) fn f32s(&mut self, values: &[f32]) {
        for &value in values {
            self.f32(value);
        }
    }

    /// LEB128, at most five bytes.
    pub(super) fn varint(&mut self, mut value: u32) {
        while value >= 0x80 {
            self.u8(value as u8 | 0x80);
            value >>= 7;
        }
        self.u8(value as u8);
    }

    pub(super) fn count(&mut self, value: usize) {
        self.varint(u32::try_from(value).unwrap_or(u32::MAX));
    }

    /// A signed integer with small magnitudes first.
    pub(super) fn signed(&mut self, value: i32) {
        self.varint(((value << 1) ^ (value >> 31)) as u32);
    }

    pub(super) fn matrix(&mut self, transform: &Affine) {
        self.f32s(&transform.as_coeffs().map(|value| value as f32));
    }

    /// 8-bit sRGB and opacity, rounded like the colors of the PDF output.
    pub(super) fn color(&mut self, [r, g, b]: [f32; 3], opacity: f32) {
        self.raw(&[r, g, b, opacity].map(|value| (value.clamp(0.0, 1.0) * 255.0).round() as u8));
    }

    pub(super) fn fill(&mut self, fill: Fill) {
        self.color([fill.r, fill.g, fill.b], fill.opacity);
    }

    /// Dash lengths and, when there are any, their offset.
    pub(super) fn dash(&mut self, dash: Option<&(Vec<f32>, f32)>) {
        match dash {
            Some((lengths, offset)) => {
                self.count(lengths.len());
                self.f32s(lengths);
                self.f32(*offset);
            }
            None => self.count(0),
        }
    }

    /// A path in its own coordinates; `None` is a path without segments.
    pub(super) fn path(&mut self, path: Option<&BezPath>) {
        let elements = path.map_or(&[][..], BezPath::elements);
        self.count(elements.len());
        for element in elements {
            let (verb, points) = verb(element);
            self.u8(verb);
            for point in points.into_iter().flatten() {
                self.f32s(&[point.x as f32, point.y as f32]);
            }
        }
    }

    /// A glyph outline in font units, as deltas in `1 / 2^shift` units.
    /// Static outlines have integer coordinates; instances and scaled
    /// components need the fraction.
    pub(super) fn outline(&mut self, path: &BezPath) {
        let points = || path.elements().iter().flat_map(|element| verb(element).1);
        let integral = points()
            .flatten()
            .all(|point| point.x.fract() == 0.0 && point.y.fract() == 0.0);
        let shift = if integral { 0 } else { 6 };
        self.count(path.elements().len());
        self.u8(shift);
        let scale = f64::from(1_u32 << shift);
        let mut last = (0, 0);
        for element in path.elements() {
            let (verb, points) = verb(element);
            self.u8(verb);
            for point in points.into_iter().flatten() {
                let next = (
                    (point.x * scale).round() as i32,
                    (point.y * scale).round() as i32,
                );
                self.signed(next.0.wrapping_sub(last.0));
                self.signed(next.1.wrapping_sub(last.1));
                last = next;
            }
        }
    }
}

fn verb(element: &PathEl) -> (u8, [Option<Point>; 3]) {
    match *element {
        PathEl::MoveTo(p) => (0, [Some(p), None, None]),
        PathEl::LineTo(p) => (1, [Some(p), None, None]),
        PathEl::QuadTo(a, b) => (2, [Some(a), Some(b), None]),
        PathEl::CurveTo(a, b, c) => (3, [Some(a), Some(b), Some(c)]),
        PathEl::ClosePath => (4, [None; 3]),
    }
}
