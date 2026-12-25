//! The second pass over a glyph: its points with their deltas, transforms and
//! offsets.

use super::{DrawError, Loader, PHANTOM_POINT_COUNT, RECURSION_LIMIT};
use crate::fonts::sfnt::GlyphId;
use crate::fonts::sfnt::fixed::{F26Dot6, Fixed, Point};
use crate::fonts::sfnt::glyf::{
    Anchor, CompositeGlyph, Glyph, ROUND_XY_TO_GRID, SCALED_COMPONENT_OFFSET, SimpleGlyph,
    UNSCALED_COMPONENT_OFFSET, USE_MY_METRICS, WE_HAVE_A_SCALE, WE_HAVE_A_TWO_BY_TWO,
    WE_HAVE_AN_X_AND_Y_SCALE,
};
use crate::fonts::sfnt::gvar::{
    Gvar, SimpleGlyphPoints, composite_glyph_deltas, simple_glyph_deltas,
};

impl<'a> Loader<'_, 'a> {
    pub(super) fn gvar(&self) -> Option<&Gvar<'a>> {
        self.outlines
            .gvar
            .as_ref()
            .filter(|_| !self.coords.is_empty())
    }

    pub(super) fn load(
        &mut self,
        glyph: Option<Glyph<'a>>,
        id: u32,
        depth: usize,
    ) -> Result<(), DrawError> {
        if depth > RECURSION_LIMIT {
            return Err(DrawError::RecursionLimitExceeded(GlyphId::new(id)));
        }
        let [x_min, _, _, y_max] = glyph.map_or([0; 4], |glyph| glyph.bounds()).map(i32::from);
        let hmtx = &self.outlines.hmtx;
        let lsb = i32::from(hmtx.glyph_side_bearing(id).unwrap_or_default());
        let advance = i32::from(hmtx.glyph_advance(id).unwrap_or_default());
        let [ascent, descent] = self.outlines.vertical_metrics.map(i32::from);
        let top_side_bearing = ascent - y_max;
        let vertical_advance = ascent - descent;
        let left = F26Dot6::from_bits(x_min - lsb);
        let top = F26Dot6::from_bits(y_max + top_side_bearing);
        self.phantom = [
            Point::new(left, F26Dot6::ZERO),
            Point::new(left + F26Dot6::from_bits(advance), F26Dot6::ZERO),
            Point::new(F26Dot6::ZERO, top),
            Point::new(F26Dot6::ZERO, top - F26Dot6::from_bits(vertical_advance)),
        ];
        match glyph {
            Some(Glyph::Simple(simple)) => self.load_simple(simple, id),
            Some(Glyph::Composite(composite)) => self.load_composite(composite, id, depth),
            None => {
                self.load_empty(id);
                Ok(())
            }
        }
    }

    /// The phantom points of a glyph without data, moved by its deltas.
    fn load_empty(&mut self, id: u32) {
        let mut unscaled = self.phantom.map(|point| point.map(F26Dot6::to_bits));
        if let Some(gvar) = self.gvar() {
            let outlines = self.outlines;
            if let Ok(Some(deltas)) =
                gvar.phantom_point_deltas(outlines.glyf, &outlines.loca, self.coords, id)
            {
                unscaled[0] = add_rounded(unscaled[0], deltas[0]);
                unscaled[1] = add_rounded(unscaled[1], deltas[1]);
            }
        }
        self.phantom = unscaled.map(|point| point.map(|value| scale_units(value, self.scale)));
    }

    fn load_simple(&mut self, glyph: SimpleGlyph<'a>, id: u32) -> Result<(), DrawError> {
        use DrawError::InsufficientMemory;
        let points_start = self.point_count;
        let point_count = glyph.point_count();
        let with_phantom = point_count + PHANTOM_POINT_COUNT;
        let point_range = points_start..points_start + with_phantom;
        let coords = self.coords;
        let gvar = self.gvar().copied();
        let scale = self.scale;
        let has_hvar = self.outlines.has_hvar;
        let Self {
            scaled,
            unscaled,
            deltas,
            iup_buffer,
            contours,
            flags,
            ..
        } = self;
        let scaled = scaled
            .get_mut(point_range.clone())
            .ok_or(InsufficientMemory)?;
        let flags = flags.get_mut(point_range).ok_or(InsufficientMemory)?;
        // The unscaled points of one glyph at a time, from the start.
        let unscaled = unscaled.get_mut(..with_phantom).ok_or(InsufficientMemory)?;
        glyph.read_points(&mut unscaled[..point_count], &mut flags[..point_count])?;
        let contours_start = self.contour_count;
        let end_points = glyph.end_points();
        let contour_count = end_points.len();
        let contours = contours
            .get_mut(contours_start..contours_start + contour_count)
            .ok_or(InsufficientMemory)?;
        let mut last_end_point = 0;
        for (end_point, contour) in end_points.zip(contours.iter_mut()) {
            if end_point < last_end_point {
                return Err(DrawError::UnorderedContours(GlyphId::new(id)));
            }
            last_end_point = end_point;
            *contour = end_point;
        }
        self.point_count += point_count;
        self.contour_count += contour_count;
        for (i, phantom) in self.phantom.iter().enumerate() {
            unscaled[point_count + i] = phantom.map(F26Dot6::to_bits);
            flags[point_count + i] = 0;
        }
        let mut have_deltas = false;
        if let Some(gvar) = gvar {
            let deltas = deltas.get_mut(..with_phantom).ok_or(InsufficientMemory)?;
            let iup_buffer = iup_buffer
                .get_mut(..with_phantom)
                .ok_or(InsufficientMemory)?;
            let points = SimpleGlyphPoints {
                points: unscaled,
                flags,
                contours,
            };
            have_deltas =
                simple_glyph_deltas(&gvar, id, coords, points, iup_buffer, deltas).is_ok();
        }
        if let (Some(scale), true) = (scale, have_deltas) {
            for (index, ((point, unscaled), delta)) in scaled
                .iter_mut()
                .zip(unscaled.iter())
                .zip(deltas.iter())
                .enumerate()
            {
                // With HVAR, FreeType rounds the phantom deltas to whole font units.
                let delta = if has_hvar && index >= point_count {
                    delta.map(|value| F26Dot6::from_i32(value.to_i32()))
                } else {
                    delta.map(Fixed::to_f26dot6)
                };
                let varied = unscaled.map(F26Dot6::from_i32) + delta;
                // The input already has six fraction bits, so remove that shift after scaling.
                *point = varied.map(|value| {
                    let scaled = scale_units(value.to_bits(), Some(scale));
                    F26Dot6::from_bits(scaled.to_i32())
                });
            }
        } else {
            if have_deltas {
                for (point, delta) in unscaled.iter_mut().zip(deltas.iter()) {
                    *point = add_rounded(*point, *delta);
                }
            }
            for (point, unscaled) in scaled.iter_mut().zip(unscaled.iter()) {
                *point = unscaled.map(|value| scale_units(value, scale));
            }
        }
        if let Some(hinting) = self.hinting {
            hinting
                .execute_outline(
                    glyph.instructions(),
                    scaled,
                    flags,
                    contours,
                    &mut self.hint_work,
                )
                .map_err(DrawError::Hinting)?;
        }
        self.phantom.copy_from_slice(&scaled[point_count..]);
        if points_start != 0 {
            // The end points of a component continue those before it.
            for contour in contours.iter_mut() {
                *contour = contour.wrapping_add(points_start as u16);
            }
        }
        Ok(())
    }

    fn load_composite(
        &mut self,
        glyph: CompositeGlyph<'a>,
        id: u32,
        depth: usize,
    ) -> Result<(), DrawError> {
        let point_base = self.point_count;
        let contour_base = self.contour_count;
        let delta_base = self.component_delta_count;
        let mut have_deltas = false;
        if let Some(gvar) = self.gvar().copied() {
            let count = glyph.components().count() + PHANTOM_POINT_COUNT;
            let deltas = self
                .composite_deltas
                .get_mut(delta_base..delta_base + count)
                .ok_or(DrawError::InsufficientMemory)?;
            if composite_glyph_deltas(&gvar, id, self.coords, deltas).is_ok() {
                let phantom_deltas = &deltas[count - PHANTOM_POINT_COUNT..];
                for (phantom, delta) in self.phantom.iter_mut().zip(phantom_deltas) {
                    *phantom += delta.map(|d| F26Dot6::from_bits(d.to_i32()));
                }
                have_deltas = true;
            }
            self.component_delta_count += count;
        }
        for phantom in &mut self.phantom {
            *phantom = phantom.map(|value| scale_units(value.to_bits(), self.scale));
        }
        for (i, component) in glyph.components().enumerate() {
            // A component sets the phantom points; they stay only with
            // USE_MY_METRICS.
            let phantom = self.phantom;
            let start = self.point_count;
            let glyph = self
                .outlines
                .loca
                .glyph(u32::from(component.glyph), self.outlines.glyf)?;
            self.load(glyph, u32::from(component.glyph), depth + 1)?;
            let end = self.point_count;
            if component.flags & USE_MY_METRICS == 0 {
                self.phantom = phantom;
            }
            let [xx, yx, xy, yy] = component
                .transform
                .map(|c| Fixed::from_bits(i32::from(c) * 4));
            let have_transform = component.flags
                & (WE_HAVE_A_SCALE | WE_HAVE_AN_X_AND_Y_SCALE | WE_HAVE_A_TWO_BY_TWO)
                != 0;
            if have_transform {
                let scaled = self.scale.is_some();
                let to_matrix_units = |value: F26Dot6| {
                    Fixed::from_bits(if scaled {
                        value.to_bits()
                    } else {
                        value.to_i32()
                    })
                };
                let from_matrix_units = |value: Fixed| {
                    if scaled {
                        F26Dot6::from_bits(value.to_bits())
                    } else {
                        F26Dot6::from_i32(value.to_bits())
                    }
                };
                for point in &mut self.scaled[start..end] {
                    let input = point.map(to_matrix_units);
                    let x = input.x * xx + input.y * xy;
                    let y = input.x * yx + input.y * yy;
                    *point = Point::new(x, y).map(from_matrix_units);
                }
            }
            let offset = match component.anchor {
                Anchor::Offset { x, y } => {
                    let (mut x, mut y) = (i32::from(x), i32::from(y));
                    let offset_flags =
                        component.flags & (SCALED_COMPONENT_OFFSET | UNSCALED_COMPONENT_OFFSET);
                    if have_transform && offset_flags == SCALED_COMPONENT_OFFSET {
                        // FreeType's guess at the scale of the offset.
                        x = (Fixed::from_bits(x) * hypot(xx, xy)).to_bits();
                        y = (Fixed::from_bits(y) * hypot(yy, yx)).to_bits();
                    }
                    if have_deltas {
                        let delta = self
                            .composite_deltas
                            .get(delta_base + i)
                            .copied()
                            .unwrap_or_default();
                        // The deltas of offsets are rounded to font units.
                        x = x.wrapping_add(delta.x.to_i32());
                        y = y.wrapping_add(delta.y.to_i32());
                    }
                    let offset = Point::new(x, y).map(|value| scale_units(value, self.scale));
                    if self.hinting.is_some() && component.flags & ROUND_XY_TO_GRID != 0 {
                        offset
                            .map(|value| F26Dot6::from_bits(value.to_bits().wrapping_add(32) & !63))
                    } else {
                        offset
                    }
                }
                Anchor::Point { base, component } => {
                    let invalid = |point| DrawError::InvalidAnchorPoint(GlyphId::new(id), point);
                    let base_point = self
                        .scaled
                        .get(point_base + usize::from(base))
                        .ok_or(invalid(base))?;
                    let component_point = self
                        .scaled
                        .get(start + usize::from(component))
                        .ok_or(invalid(component))?;
                    *base_point - *component_point
                }
            };
            if offset.x != F26Dot6::ZERO || offset.y != F26Dot6::ZERO {
                for point in &mut self.scaled[start..end] {
                    *point += offset;
                }
            }
        }
        if have_deltas {
            self.component_delta_count = delta_base;
        }
        if let Some(hinting) = self.hinting
            && !glyph.instructions().is_empty()
        {
            let end = self.point_count + PHANTOM_POINT_COUNT;
            let scaled = self
                .scaled
                .get_mut(point_base..end)
                .ok_or(DrawError::InsufficientMemory)?;
            let flags = self
                .flags
                .get_mut(point_base..end)
                .ok_or(DrawError::InsufficientMemory)?;
            let phantom_start = self.point_count - point_base;
            scaled[phantom_start..].copy_from_slice(&self.phantom);
            flags[phantom_start..].fill(0);
            let contours: Vec<u16> = self.contours[contour_base..self.contour_count]
                .iter()
                .map(|&point| point.wrapping_sub(point_base as u16))
                .collect();
            hinting
                .execute_outline(
                    glyph.instructions(),
                    scaled,
                    flags,
                    &contours,
                    &mut self.hint_work,
                )
                .map_err(DrawError::Hinting)?;
            self.phantom.copy_from_slice(&scaled[phantom_start..]);
        }
        Ok(())
    }
}

fn scale_units(value: i32, scale: Option<Fixed>) -> F26Dot6 {
    match scale {
        Some(scale) => F26Dot6::from_bits((Fixed::from_bits(value) * scale).to_bits()),
        None => F26Dot6::from_i32(value),
    }
}

/// `point` moved by `delta` rounded to font units.
fn add_rounded(point: Point<i32>, delta: Point<Fixed>) -> Point<i32> {
    Point::new(
        point.x.wrapping_add(delta.x.to_i32()),
        point.y.wrapping_add(delta.y.to_i32()),
    )
}

/// FreeType's approximation of the length of a vector.
fn hypot(a: Fixed, b: Fixed) -> Fixed {
    let a = a.to_bits().wrapping_abs();
    let b = b.to_bits().wrapping_abs();
    Fixed::from_bits(if a > b {
        a.wrapping_add(b.wrapping_mul(3) >> 3)
    } else {
        b.wrapping_add(a.wrapping_mul(3) >> 3)
    })
}
