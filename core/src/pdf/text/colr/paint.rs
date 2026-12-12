//! Resolve COLRv1 paint records and visit their drawing operations.

use super::ColrBuilder;
use super::gradient::{self, Gradient};
use super::tables::{Colr, Root, Variations, offset24, records, relative};
use crate::fonts::sfnt::read::read;
use crate::fonts::sfnt::{F2Dot14, GlyphId};
use crate::geometry::matrix::Matrix;

/// Bound the graph depth, the number of expanded paint records and the total
/// number of gradient stops read for a glyph.
const MAX_DEPTH: usize = 64;
const MAX_PAINT_WORK: usize = 1 << 16;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Extend {
    Pad,
    Repeat,
    Reflect,
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum CompositeMode {
    Clear,
    Src,
    Dest,
    SrcOver,
    DestOver,
    SrcIn,
    DestIn,
    SrcOut,
    DestOut,
    SrcAtop,
    DestAtop,
    Xor,
    Plus,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Multiply,
    HslHue,
    HslSaturation,
    HslColor,
    HslLuminosity,
    Unknown,
}

impl CompositeMode {
    pub(super) fn from_byte(byte: u8) -> Self {
        use CompositeMode::*;
        const MODES: [CompositeMode; 28] = [
            Clear,
            Src,
            Dest,
            SrcOver,
            DestOver,
            SrcIn,
            DestIn,
            SrcOut,
            DestOut,
            SrcAtop,
            DestAtop,
            Xor,
            Plus,
            Screen,
            Overlay,
            Darken,
            Lighten,
            ColorDodge,
            ColorBurn,
            HardLight,
            SoftLight,
            Difference,
            Exclusion,
            Multiply,
            HslHue,
            HslSaturation,
            HslColor,
            HslLuminosity,
        ];
        MODES.get(usize::from(byte)).copied().unwrap_or(Unknown)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ColorStop {
    pub(super) offset: f32,
    pub(super) palette_index: u16,
    pub(super) alpha: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Point {
    pub(super) x: f32,
    pub(super) y: f32,
}

impl Point {
    pub(super) fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

pub(super) enum Brush<'a> {
    Solid {
        palette_index: u16,
        alpha: f32,
    },
    LinearGradient {
        p0: Point,
        p1: Point,
        color_stops: &'a [ColorStop],
        extend: Extend,
    },
    RadialGradient {
        c0: Point,
        r0: f32,
        c1: Point,
        r1: f32,
        color_stops: &'a [ColorStop],
        extend: Extend,
    },
    SweepGradient {
        c0: Point,
        start_angle: f32,
        end_angle: f32,
        color_stops: &'a [ColorStop],
        extend: Extend,
    },
}

pub(super) fn paint(
    colr: Colr<'_>,
    root: Root,
    glyph: GlyphId,
    coords: &[F2Dot14],
    painter: &mut ColrBuilder<'_>,
) -> Option<()> {
    match root {
        Root::V0(layers) => {
            for layer in layers {
                let (glyph, palette_index) = colr.v0_layer(layer)?;
                painter.push_clip_glyph(glyph);
                painter.fill(Brush::Solid {
                    palette_index,
                    alpha: 1.0,
                });
                painter.pop_clip();
            }
            Some(())
        }
        Root::V1(offset) => {
            let mut graph = PaintGraph {
                colr,
                variations: Variations::new(colr, coords),
                active: Vec::new(),
                remaining: MAX_PAINT_WORK,
            };
            graph.visit_glyph(glyph, offset, painter)
        }
    }
}

struct PaintGraph<'a> {
    colr: Colr<'a>,
    variations: Variations<'a>,
    active: Vec<usize>,
    remaining: usize,
}

impl PaintGraph<'_> {
    fn visit_glyph(
        &mut self,
        glyph: GlyphId,
        offset: usize,
        painter: &mut ColrBuilder<'_>,
    ) -> Option<()> {
        let clip = self.colr.clip(glyph, &self.variations);
        if let Some(clip) = clip {
            painter.push_clip_box(clip);
        }
        self.visit(offset, painter)?;
        if clip.is_some() {
            painter.pop_clip();
        }
        Some(())
    }

    fn visit(&mut self, offset: usize, painter: &mut ColrBuilder<'_>) -> Option<()> {
        self.remaining = self.remaining.checked_sub(1)?;
        if self.active.len() == MAX_DEPTH || self.active.contains(&offset) {
            return None;
        }
        let data = self.colr.paint(offset)?;
        self.active.push(offset);
        let result = self.visit_record(offset, data, painter);
        self.active.pop();
        result
    }

    fn visit_record(
        &mut self,
        offset: usize,
        data: &[u8],
        painter: &mut ColrBuilder<'_>,
    ) -> Option<()> {
        let child = |field| relative(offset, offset24(data, field)?);
        let glyph = |field| read::<u16>(data, field).map(|id| GlyphId::new(u32::from(id)));
        let format = *data.first()?;
        match format {
            1 => {
                let start = read::<u32>(data, 2)? as usize;
                let end = start.checked_add(usize::from(data[1]))?;
                for index in start..end {
                    self.visit(self.colr.v1_layer(index)?, painter)?;
                }
            }
            2 | 3 => {
                let [alpha] = fields(&self.variations, data, 3, format == 3, [Field::Fraction])?;
                painter.fill(Brush::Solid {
                    palette_index: read(data, 1)?,
                    alpha,
                });
            }
            4..=9 => {
                let variable = format % 2 == 1;
                let color_line = self.colr.at(child(1)?)?;
                let (extend, stops) = self.stops(color_line, variable)?;
                let details = match format {
                    4 | 5 => Gradient::Linear(fields(
                        &self.variations,
                        data,
                        4,
                        variable,
                        [Field::Signed; 6],
                    )?),
                    6 | 7 => {
                        use Field::{Signed as S, Unsigned as U};
                        Gradient::Radial(fields(
                            &self.variations,
                            data,
                            4,
                            variable,
                            [S, S, U, S, S, U],
                        )?)
                    }
                    _ => {
                        use Field::{Fraction as F, Signed as S};
                        Gradient::Sweep(fields(&self.variations, data, 4, variable, [S, S, F, F])?)
                    }
                };
                gradient::fill(details, extend, stops, painter);
            }
            10 => {
                painter.push_clip_glyph(glyph(4)?);
                self.visit(child(1)?, painter)?;
                painter.pop_clip();
            }
            11 => {
                let glyph = glyph(1)?;
                self.visit_glyph(glyph, self.colr.v1_base(glyph)?, painter)?;
            }
            12..=31 => {
                let transform = self.transform(format, data, offset)?;
                painter.push_transform(transform);
                self.visit(child(1)?, painter)?;
                painter.pop_transform();
            }
            32 => {
                painter.push_layer(CompositeMode::SrcOver);
                self.visit(child(5)?, painter)?;
                let mode = CompositeMode::from_byte(data[4]);
                painter.push_layer(mode);
                self.visit(child(1)?, painter)?;
                painter.pop_layer();
                painter.pop_layer();
            }
            _ => return None,
        }
        Some(())
    }

    fn stops(&mut self, data: &[u8], variable: bool) -> Option<(Extend, Vec<ColorStop>)> {
        let extend = match *data.first()? {
            0 => Extend::Pad,
            1 => Extend::Repeat,
            2 => Extend::Reflect,
            _ => Extend::Unknown,
        };
        let count = usize::from(read::<u16>(data, 1)?);
        self.remaining = self.remaining.checked_sub(count)?;
        let resolve = |data: &[u8]| {
            let [offset, alpha] = if variable {
                self.variations.deltas(read(data, 6)?)
            } else {
                [0.0; 2]
            };
            Some(ColorStop {
                offset: fraction(read::<i16>(data, 0)?, offset),
                palette_index: read(data, 2)?,
                alpha: fraction(read::<i16>(data, 4)?, alpha),
            })
        };
        // An array that extends past the table reads as empty.
        let mut stops = if variable {
            records::<10>(data, 3, count)
                .unwrap_or_default()
                .iter()
                .map(|record| resolve(record))
                .collect::<Option<Vec<_>>>()?
        } else {
            records::<6>(data, 3, count)
                .unwrap_or_default()
                .iter()
                .map(|record| resolve(record))
                .collect::<Option<Vec<_>>>()?
        };
        stops.sort_by(|first, second| first.offset.total_cmp(&second.offset));
        Some((extend, stops))
    }

    fn transform(&self, format: u8, data: &[u8], offset: usize) -> Option<Matrix> {
        use Field::{Fraction as F, Signed as S};
        let var = format % 2 == 1;
        let variations = &self.variations;
        let center = |x, y| Some(Point::new(x, y));
        Some(match format {
            12 | 13 => {
                let offset = relative(offset, offset24(data, 4)?)?;
                let data = self.colr.at(offset)?;
                let deltas = if var {
                    variations.deltas(read(data, 24)?)
                } else {
                    [0.0; 6]
                };
                let fixed = |index: usize| {
                    let value = read::<i32>(data, index * 4)?;
                    const SCALE: f64 = 1.0 / 65536.0;
                    Some((f64::from(value) * SCALE) as f32 + (*deltas.get(index)? * SCALE) as f32)
                };
                Matrix::from_row(
                    fixed(0)?,
                    fixed(1)?,
                    fixed(2)?,
                    fixed(3)?,
                    fixed(4)?,
                    fixed(5)?,
                )
            }
            14 | 15 => {
                let [x, y] = fields(variations, data, 4, var, [S, S])?;
                Matrix::from_translate(x, y)
            }
            16 | 17 => {
                let [sx, sy] = fields(variations, data, 4, var, [F, F])?;
                scale(sx, sy, None)
            }
            18 | 19 => {
                let [sx, sy, x, y] = fields(variations, data, 4, var, [F, F, S, S])?;
                scale(sx, sy, center(x, y))
            }
            20 | 21 => {
                let [s] = fields(variations, data, 4, var, [F])?;
                scale(s, s, None)
            }
            22 | 23 => {
                let [s, x, y] = fields(variations, data, 4, var, [F, S, S])?;
                scale(s, s, center(x, y))
            }
            24 | 25 => rotate(fields(variations, data, 4, var, [F])?[0], None),
            26 | 27 => {
                let [angle, x, y] = fields(variations, data, 4, var, [F, S, S])?;
                rotate(angle, center(x, y))
            }
            28 | 29 => {
                let [x, y] = fields(variations, data, 4, var, [F, F])?;
                skew(x, y, None)
            }
            30 | 31 => {
                let [x_angle, y_angle, x, y] = fields(variations, data, 4, var, [F, F, S, S])?;
                skew(x_angle, y_angle, center(x, y))
            }
            _ => return None,
        })
    }
}

#[derive(Clone, Copy)]
enum Field {
    Signed,
    Unsigned,
    Fraction,
}

fn fields<const N: usize>(
    variations: &Variations<'_>,
    data: &[u8],
    start: usize,
    variable: bool,
    fields: [Field; N],
) -> Option<[f32; N]> {
    let deltas = if variable {
        variations.deltas(read(data, start + 2 * N)?)
    } else {
        [0.0; N]
    };
    let mut values = [0.0; N];
    for (index, ((value, kind), delta)) in values.iter_mut().zip(fields).zip(deltas).enumerate() {
        let raw = read::<u16>(data, start + index * 2)?;
        *value = match kind {
            Field::Signed => f32::from(raw as i16) + delta as f32,
            Field::Unsigned => f32::from(raw) + delta as f32,
            Field::Fraction => fraction(raw as i16, delta),
        };
    }
    Some(values)
}

fn fraction(raw: i16, delta: f64) -> f32 {
    const SCALE: f64 = 1.0 / 16384.0;
    (f64::from(raw) * SCALE) as f32 + (delta * SCALE) as f32
}

fn rotate(angle: f32, center: Option<Point>) -> Matrix {
    let radians = (angle * 180.0).to_radians();
    let sin = radians.sin();
    let cos = radians.cos();
    let (x, y) = center.map_or((0.0, 0.0), |p| {
        (
            sin * p.y + (1.0 - cos) * p.x,
            -sin * p.x + (1.0 - cos) * p.y,
        )
    });
    Matrix::from_row(cos, sin, -sin, cos, x, y)
}

fn scale(x: f32, y: f32, center: Option<Point>) -> Matrix {
    let (tx, ty) = center.map_or((0.0, 0.0), |p| (p.x - x * p.x, p.y - y * p.y));
    Matrix::from_row(x, 0.0, 0.0, y, tx, ty)
}

fn skew(x: f32, y: f32, center: Option<Point>) -> Matrix {
    let tx = (x * 180.0).to_radians().tan();
    let ty = (y * 180.0).to_radians().tan();
    let (x, y) = center.map_or((0.0, 0.0), |p| (tx * p.y, -ty * p.x));
    Matrix::from_row(1.0, ty, -tx, 1.0, x, y)
}
