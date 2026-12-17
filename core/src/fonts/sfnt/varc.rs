//! OpenType variable composite glyphs (VARC). Component glyphs are drawn
//! with their own normalized coordinates and accumulated affine transform.

use std::fmt;

use crate::fonts::pen::OutlinePen;
use crate::fonts::ps::{self, CffOutlines};
use crate::geometry::matrix::Matrix;

use super::layout::Coverage;
use super::read::{Array, Cursor, read};
use super::{F2Dot14, FontRef, GlyfOutlines, GlyphId, Location, Tag};

mod tuples;
use tuples::{Packed, VariationStore, offset, uint24, uint32var};

#[cfg(test)]
mod reference_tests;
#[cfg(test)]
mod tests;

const MAX_AXES: usize = 512;
const MAX_DEPTH: usize = 32;
const MAX_WORK: usize = 1 << 20;
const MAX_SEGMENTS: usize = 1 << 18;

const RESET_AXES: u32 = 1;
const HAVE_AXES: u32 = 1 << 1;
const VARY_AXES: u32 = 1 << 2;
const VARY_TRANSFORM: u32 = 1 << 3;
const HAVE_CONDITION: u32 = 1 << 7;
const WIDE_GLYPH: u32 = 1 << 12;

const TRANSFORM_BITS: [u32; 9] = [
    1 << 4,
    1 << 5,
    1 << 6,
    1 << 8,
    1 << 9,
    1 << 13,
    1 << 14,
    1 << 10,
    1 << 11,
];

/// The variable composite outlines of an SFNT face.
pub struct VarcOutlines<'a> {
    coverage: Coverage<'a>,
    records: ps::Index<'a>,
    axis_indices: Option<ps::Index<'a>>,
    conditions: Option<&'a [u8]>,
    variations: Option<VariationStore<'a>>,
    base: BaseOutlines<'a>,
    axes: usize,
    units_per_em: u16,
}

enum BaseOutlines<'a> {
    Glyf(GlyfOutlines<'a>),
    Cff(Box<CffOutlines<'a>>),
}

impl<'a> VarcOutlines<'a> {
    pub(super) fn new(font: &FontRef<'a>) -> Option<Self> {
        let data = font.table_data(Tag::new(b"VARC"))?;
        if read::<u32>(data, 0)? != 0x0001_0000 {
            return None;
        }
        let coverage = Coverage::read(offset(data, 4)?).ok()?;
        let records = ps::Index::new_cff2(offset(data, 20)?).ok()?;
        let base = if let Some(glyf) = font.glyf_outlines() {
            BaseOutlines::Glyf(glyf)
        } else {
            BaseOutlines::Cff(Box::new(CffOutlines::new(font)?))
        };
        let axes = font.fvar().map_or(0, |fvar| usize::from(fvar.axis_count()));
        if axes > MAX_AXES {
            return None;
        }
        Some(Self {
            coverage,
            records,
            axis_indices: offset(data, 16).and_then(|data| ps::Index::new_cff2(data).ok()),
            conditions: offset(data, 12),
            variations: offset(data, 8).and_then(VariationStore::read),
            base,
            axes,
            units_per_em: font.head().map_or(0, |head| head.units_per_em()),
        })
    }

    /// The variable composite for a covered glyph.
    pub fn get(&self, glyph: GlyphId) -> Option<VarcOutline<'_, 'a>> {
        Some(VarcOutline {
            outlines: self,
            glyph,
            record: self.record(glyph)?,
        })
    }

    fn record(&self, glyph: GlyphId) -> Option<&'a [u8]> {
        self.records
            .get(usize::from(self.coverage.index(glyph)?))
            .ok()
    }

    fn condition(
        &self,
        index: u32,
        coords: &[F2Dot14],
        work: &mut Work,
    ) -> Result<bool, VarcError> {
        let data = self.conditions.ok_or(VarcError::InvalidData)?;
        let count = read::<u32>(data, 0).ok_or(VarcError::InvalidData)?;
        let entry = Array::<u32>::new(data, 4, count as usize)
            .get(index as usize)
            .ok_or(VarcError::InvalidData)?;
        let condition = data.get(entry as usize..).ok_or(VarcError::InvalidData)?;
        self.evaluate(condition, coords, work, 0)
    }

    fn evaluate(
        &self,
        data: &[u8],
        coords: &[F2Dot14],
        work: &mut Work,
        depth: usize,
    ) -> Result<bool, VarcError> {
        work.spend(1)?;
        if depth >= MAX_DEPTH {
            return Err(VarcError::Limit);
        }
        let mut cursor = Cursor::new(data);
        let mut get = || cursor.read::<u16>().ok_or(VarcError::InvalidData);
        match get()? {
            1 => {
                let coord = coords.get(usize::from(get()?)).copied().unwrap_or_default();
                let min = F2Dot14::from_bits(get()? as i16);
                let max = F2Dot14::from_bits(get()? as i16);
                Ok(coord >= min && coord <= max)
            }
            2 => {
                let mut value = [f32::from(get()? as i16)];
                let index = cursor.read().ok_or(VarcError::InvalidData)?;
                self.add_variation(index, coords, &mut value, work)?;
                Ok(value[0] > 0.0)
            }
            op @ (3 | 4) => {
                let count = cursor.read::<u8>().ok_or(VarcError::InvalidData)?;
                let shortcut = op == 4;
                for _ in 0..count {
                    let child = uint24(&mut cursor).ok_or(VarcError::InvalidData)? as usize;
                    let data = data.get(child..).ok_or(VarcError::InvalidData)?;
                    if self.evaluate(data, coords, work, depth + 1)? == shortcut {
                        return Ok(shortcut);
                    }
                }
                Ok(!shortcut)
            }
            5 => {
                let child = uint24(&mut cursor).ok_or(VarcError::InvalidData)? as usize;
                let data = data.get(child..).ok_or(VarcError::InvalidData)?;
                Ok(!self.evaluate(data, coords, work, depth + 1)?)
            }
            _ => Err(VarcError::InvalidData),
        }
    }

    fn add_variation(
        &self,
        index: u32,
        coords: &[F2Dot14],
        values: &mut [f32],
        work: &mut Work,
    ) -> Result<(), VarcError> {
        if index != u32::MAX && !values.is_empty() {
            self.variations
                .as_ref()
                .ok_or(VarcError::InvalidData)?
                .add(index, coords, values, work)?;
        }
        Ok(())
    }

    fn component(&self, cursor: &mut Cursor<'_>, work: &mut Work) -> Result<Component, VarcError> {
        work.spend(1)?;
        let flags = uint32var(cursor).ok_or(VarcError::InvalidData)?;
        let id = if flags & WIDE_GLYPH == 0 {
            cursor.read::<u16>().map(u32::from)
        } else {
            uint24(cursor)
        }
        .ok_or(VarcError::InvalidData)?;
        let mut encoded = |bit| {
            if flags & bit != 0 {
                uint32var(cursor).map(Some).ok_or(VarcError::InvalidData)
            } else {
                Ok(None)
            }
        };
        let condition = encoded(HAVE_CONDITION)?;
        let axes = if let Some(axis_record) = encoded(HAVE_AXES)? {
            let bytes = self
                .axis_indices
                .ok_or(VarcError::InvalidData)?
                .get(axis_record as usize)
                .map_err(|_| VarcError::InvalidData)?;
            let mut reader = Packed::default();
            let mut indices = Cursor::new(bytes);
            let mut axes = Vec::new();
            while reader.has_values(&indices) {
                work.spend(1)?;
                let axis = reader.next(&mut indices).ok_or(VarcError::InvalidData)?;
                let axis = usize::try_from(axis).map_err(|_| VarcError::InvalidData)?;
                if axis >= self.axes || axes.len() >= self.axes {
                    return Err(VarcError::InvalidData);
                }
                axes.push(axis);
            }
            axes
        } else {
            Vec::new()
        };
        let mut values = Vec::with_capacity(axes.len());
        let mut axis_tuple = Packed::default();
        for _ in 0..axes.len() {
            values.push(axis_tuple.next(cursor).ok_or(VarcError::InvalidData)? as f32);
        }

        let read_index = |cursor: &mut Cursor<'_>, bit| {
            if flags & bit != 0 {
                uint32var(cursor).ok_or(VarcError::InvalidData)
            } else {
                Ok(u32::MAX)
            }
        };
        let axes_variation = read_index(cursor, VARY_AXES)?;
        let transform_variation = read_index(cursor, VARY_TRANSFORM)?;
        let mut transform = [0.0, 0.0, 0.0, 1024.0, 1024.0, 0.0, 0.0, 0.0, 0.0];
        for (bit, field) in TRANSFORM_BITS.into_iter().zip(&mut transform) {
            if flags & bit != 0 {
                *field = f32::from(cursor.read::<i16>().ok_or(VarcError::InvalidData)?);
            }
        }
        for _ in 0..(flags >> 15).count_ones() {
            uint32var(cursor).ok_or(VarcError::InvalidData)?;
        }
        Ok(Component {
            glyph: GlyphId::new(id),
            flags,
            condition,
            axes,
            values,
            axes_variation,
            transform_variation,
            transform,
        })
    }
}

/// A covered glyph and its component records.
pub struct VarcOutline<'f, 'a> {
    outlines: &'f VarcOutlines<'a>,
    glyph: GlyphId,
    record: &'a [u8],
}

impl VarcOutline<'_, '_> {
    /// Draw in font units, or at a specific number of pixels per em.
    pub fn draw(
        &self,
        location: &Location,
        ppem: Option<f32>,
        pen: &mut impl OutlinePen,
    ) -> Result<(), VarcError> {
        let mut coords = location.coords().to_vec();
        coords.resize(self.outlines.axes, F2Dot14::ZERO);
        let root = Location::new(coords);
        let scale = ppem
            .filter(|_| self.outlines.units_per_em != 0)
            .map_or(1.0, |size| size / f32::from(self.outlines.units_per_em));
        let mut drawing = Drawing {
            outlines: self.outlines,
            root: &root,
            ppem,
            scale,
            pen,
            work: Work(MAX_WORK),
            segments: MAX_SEGMENTS,
            stack: Vec::new(),
        };
        drawing.draw(self.glyph, self.record, &root, Matrix::IDENTITY)
    }
}

struct Component {
    glyph: GlyphId,
    flags: u32,
    condition: Option<u32>,
    axes: Vec<usize>,
    values: Vec<f32>,
    axes_variation: u32,
    transform_variation: u32,
    transform: [f32; 9],
}

impl Component {
    fn matrix(
        &mut self,
        outlines: &VarcOutlines<'_>,
        coords: &[F2Dot14],
        scale: f32,
        work: &mut Work,
    ) -> Result<Matrix, VarcError> {
        if self.transform_variation != u32::MAX {
            let mut deltas = [0.0; 9];
            let present = TRANSFORM_BITS
                .iter()
                .filter(|&&bit| self.flags & bit != 0)
                .count();
            outlines.add_variation(
                self.transform_variation,
                coords,
                &mut deltas[..present],
                work,
            )?;
            let mut deltas = deltas.into_iter();
            for (bit, value) in TRANSFORM_BITS.into_iter().zip(&mut self.transform) {
                if self.flags & bit != 0 {
                    *value += deltas.next().unwrap_or_default();
                }
            }
        }
        let [dx, dy, rotation, sx, mut sy, kx, ky, cx, cy] = self.transform;
        if self.flags & TRANSFORM_BITS[4] == 0 {
            sy = sx;
        }
        let angle = std::f32::consts::PI / 4096.0;
        let (sin, cos) = (angle * rotation).sin_cos();
        let matrix = Matrix::from_translate((cx + dx) * scale, (cy + dy) * scale)
            .pre_concat(Matrix::from_row(cos, sin, -sin, cos, 0.0, 0.0))
            .pre_concat(Matrix::from_scale(sx / 1024.0, sy / 1024.0))
            .pre_concat(Matrix::from_row(
                1.0,
                (ky * angle).tan(),
                (-kx * angle).tan(),
                1.0,
                0.0,
                0.0,
            ))
            .pre_concat(Matrix::from_translate(-cx * scale, -cy * scale));
        if matrix.pdf().into_iter().any(|value| !value.is_finite()) {
            return Err(VarcError::InvalidData);
        }
        Ok(matrix)
    }
}

struct Drawing<'f, 'a, P> {
    outlines: &'f VarcOutlines<'a>,
    root: &'f Location,
    ppem: Option<f32>,
    scale: f32,
    pen: &'f mut P,
    work: Work,
    segments: usize,
    stack: Vec<GlyphId>,
}

impl<P: OutlinePen> Drawing<'_, '_, P> {
    fn draw(
        &mut self,
        glyph: GlyphId,
        record: &[u8],
        location: &Location,
        parent: Matrix,
    ) -> Result<(), VarcError> {
        if self.stack.len() >= MAX_DEPTH {
            return Err(VarcError::Limit);
        }
        self.stack.push(glyph);
        let mut components = Cursor::new(record);
        while components.has_remaining() {
            let mut component = self.outlines.component(&mut components, &mut self.work)?;
            let coords = location.coords();
            if let Some(index) = component.condition
                && !self.outlines.condition(index, coords, &mut self.work)?
            {
                continue;
            }
            let matrix = parent.pre_concat(component.matrix(
                self.outlines,
                coords,
                self.scale,
                &mut self.work,
            )?);
            let inherited = if component.flags & RESET_AXES == 0 {
                location
            } else {
                self.root
            };
            let modified;
            let location = if component.axes.is_empty() {
                inherited
            } else {
                self.outlines.add_variation(
                    component.axes_variation,
                    coords,
                    &mut component.values,
                    &mut self.work,
                )?;
                let mut coords = inherited.coords().to_vec();
                for (axis, value) in component.axes.into_iter().zip(component.values) {
                    coords[axis] = F2Dot14::from_bits(value.round() as i16);
                }
                modified = Location::new(coords);
                &modified
            };
            let child = component.glyph;
            if !self.stack.contains(&child)
                && let Some(record) = self.outlines.record(child)
            {
                self.draw(child, record, location, matrix)?;
            } else {
                self.draw_base(child, location, matrix)?;
            }
        }
        self.stack.pop();
        Ok(())
    }

    fn draw_base(
        &mut self,
        glyph: GlyphId,
        location: &Location,
        matrix: Matrix,
    ) -> Result<(), VarcError> {
        let mut pen = TransformedPen {
            pen: self.pen,
            matrix,
            remaining: &mut self.segments,
            limit: false,
        };
        match &self.outlines.base {
            BaseOutlines::Glyf(outlines) => {
                let outline = outlines.get(glyph).ok_or(VarcError::MissingGlyph)?;
                match self.ppem {
                    Some(size) => outline.draw_scaled(location, size, &mut pen),
                    None => outline.draw(location, &mut pen),
                }
                .map_err(VarcError::TrueType)?;
            }
            BaseOutlines::Cff(outlines) => {
                outlines
                    .draw_at(glyph, self.ppem, location.coords(), &mut pen)
                    .map_err(VarcError::PostScript)?;
            }
        }
        if pen.limit {
            Err(VarcError::Limit)
        } else {
            Ok(())
        }
    }
}

struct Work(usize);

impl Work {
    fn spend(&mut self, amount: usize) -> Result<(), VarcError> {
        self.0 = self.0.checked_sub(amount).ok_or(VarcError::Limit)?;
        Ok(())
    }
}

struct TransformedPen<'a, P> {
    pen: &'a mut P,
    matrix: Matrix,
    remaining: &'a mut usize,
    limit: bool,
}

impl<P> TransformedPen<'_, P> {
    fn advance(&mut self) -> bool {
        if let Some(remaining) = self.remaining.checked_sub(1) {
            *self.remaining = remaining;
            true
        } else {
            self.limit = true;
            false
        }
    }
}

impl<P: OutlinePen> OutlinePen for TransformedPen<'_, P> {
    fn move_to(&mut self, x: f32, y: f32) {
        if self.advance() {
            let (x, y) = self.matrix.map(x, y);
            self.pen.move_to(x, y);
        }
    }
    fn line_to(&mut self, x: f32, y: f32) {
        if self.advance() {
            let (x, y) = self.matrix.map(x, y);
            self.pen.line_to(x, y);
        }
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        if self.advance() {
            let (cx, cy) = self.matrix.map(cx, cy);
            let (x, y) = self.matrix.map(x, y);
            self.pen.quad_to(cx, cy, x, y);
        }
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        if self.advance() {
            let (ax, ay) = self.matrix.map(ax, ay);
            let (bx, by) = self.matrix.map(bx, by);
            let (x, y) = self.matrix.map(x, y);
            self.pen.curve_to(ax, ay, bx, by, x, y);
        }
    }
    fn close(&mut self) {
        if self.advance() {
            self.pen.close();
        }
    }
}

/// Why a composite glyph could not be drawn.
#[derive(Debug)]
pub enum VarcError {
    /// A component or one of its substructures is malformed.
    InvalidData,
    /// The composite exceeds the nesting, work or output limits.
    Limit,
    /// A component has no outline in the base format.
    MissingGlyph,
    /// A TrueType component failed to draw.
    TrueType(super::DrawError),
    /// A PostScript component failed to draw.
    PostScript(ps::Error),
}

impl fmt::Display for VarcError {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidData => fmt.write_str("invalid variable composite glyph"),
            Self::Limit => fmt.write_str("variable composite glyph exceeds drawing limits"),
            Self::MissingGlyph => fmt.write_str("variable composite component has no base outline"),
            Self::TrueType(error) => error.fmt(fmt),
            Self::PostScript(error) => error.fmt(fmt),
        }
    }
}
