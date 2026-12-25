//! The deltas of the points of an outline.

use std::ops::RangeInclusive;

use super::Gvar;
use crate::fonts::sfnt::ReadError;
use crate::fonts::sfnt::fixed::{F2Dot14, Fixed, Point};

/// The point flag that marks points with an explicit delta.
pub(crate) const HAS_DELTA: u8 = 0x04;

/// The points of a simple glyph (phantom points included) with their flags
/// and the end points of its contours.
pub(crate) struct SimpleGlyphPoints<'p> {
    pub(crate) points: &'p [Point<i32>],
    pub(crate) flags: &'p mut [u8],
    pub(crate) contours: &'p [u16],
}

/// Computes the deltas of the points (phantom points included) of a simple
/// glyph into `deltas`, as `skrifa`'s `deltas::simple_glyph`: sparse tuples
/// are interpolated (IUP) in `iup_buffer`, and the flags keep the delta
/// markers. If the glyph's variation data cannot be read, `deltas` is left
/// as it is.
pub(crate) fn simple_glyph_deltas(
    gvar: &Gvar<'_>,
    glyph: u32,
    coords: &[F2Dot14],
    simple: SimpleGlyphPoints<'_>,
    iup_buffer: &mut [Point<Fixed>],
    deltas: &mut [Point<Fixed>],
) -> Result<(), ReadError> {
    let SimpleGlyphPoints {
        points,
        flags,
        contours,
    } = simple;
    if iup_buffer.len() < points.len() || points.len() < 4 {
        return Err(ReadError::OutOfBounds);
    }
    if gvar.glyph_variation_data(glyph).is_err() {
        return Ok(());
    }
    deltas.fill(Point::default());
    let Ok(Some(data)) = gvar.glyph_variation_data(glyph) else {
        return Ok(());
    };
    for (tuple, scalar) in data.active_tuples(coords) {
        if tuple.has_deltas_for_all_points() {
            tuple.accumulate_dense_deltas(deltas, scalar)?;
            continue;
        }
        for ((flag, point), iup) in flags.iter_mut().zip(points).zip(iup_buffer.iter_mut()) {
            *iup = point.map(Fixed::from_i32);
            *flag &= !HAS_DELTA;
        }
        tuple.accumulate_sparse_deltas(iup_buffer, flags, scalar)?;
        interpolate_deltas(points, flags, contours, iup_buffer).ok_or(ReadError::OutOfBounds)?;
        for ((delta, point), iup) in deltas.iter_mut().zip(points).zip(iup_buffer.iter()) {
            *delta += *iup - point.map(Fixed::from_i32);
        }
    }
    Ok(())
}

/// Computes the deltas of the components (their offsets) and phantom
/// points of a composite glyph into `deltas`.
pub(crate) fn composite_glyph_deltas(
    gvar: &Gvar<'_>,
    glyph: u32,
    coords: &[F2Dot14],
    deltas: &mut [Point<Fixed>],
) -> Result<(), ReadError> {
    deltas.fill(Point::default());
    let Ok(Some(data)) = gvar.glyph_variation_data(glyph) else {
        return Ok(());
    };
    for (tuple, scalar) in data.active_tuples(coords) {
        if tuple.has_deltas_for_all_points() {
            tuple.accumulate_dense_deltas(deltas, scalar)?;
            continue;
        }
        for delta in tuple.deltas() {
            if let Some(target) = deltas.get_mut(usize::from(delta.position)) {
                *target += delta.apply_scalar(scalar);
            }
        }
    }
    Ok(())
}

/// Interpolates the points without a delta of each contour between the
/// points with one (IUP), as FreeType does; `None` on inconsistent data.
fn interpolate_deltas(
    points: &[Point<i32>],
    flags: &[u8],
    contours: &[u16],
    out: &mut [Point<Fixed>],
) -> Option<()> {
    let has_delta = |index: usize| flags.get(index).map(|flag| flag & HAS_DELTA != 0);
    let mut point = 0usize;
    for &end in contours {
        let end = usize::from(end);
        let first = point;
        while point <= end && !has_delta(point)? {
            point += 1;
        }
        if point > end {
            continue;
        }
        let first_delta = point;
        let mut current = point;
        point += 1;
        while point <= end {
            if has_delta(point)? {
                interpolate(points, out, current + 1..=point - 1, current, point)?;
                current = point;
            }
            point += 1;
        }
        if current == first_delta {
            shift(points, out, first..=end, current)?;
        } else {
            interpolate(points, out, current + 1..=end, current, first_delta)?;
            if first_delta > 0 {
                interpolate(points, out, first..=first_delta - 1, current, first_delta)?;
            }
        }
    }
    Some(())
}

/// Moves the points of `range` other than `reference` by its delta.
fn shift(
    points: &[Point<i32>],
    out: &mut [Point<Fixed>],
    range: RangeInclusive<usize>,
    reference: usize,
) -> Option<()> {
    let reference_in = points.get(reference)?.map(Fixed::from_i32);
    let reference_out = *out.get(reference)?;
    let delta = reference_out - reference_in;
    if delta.x == Fixed::ZERO && delta.y == Fixed::ZERO {
        return Some(());
    }
    for point in out.get_mut(*range.start()..reference)? {
        *point += delta;
    }
    for point in out.get_mut(reference + 1..=*range.end())? {
        *point += delta;
    }
    Some(())
}

/// Interpolates the points of `range` between the points `first` and
/// `second`, each coordinate on its own.
fn interpolate(
    points: &[Point<i32>],
    out: &mut [Point<Fixed>],
    range: RangeInclusive<usize>,
    first: usize,
    second: usize,
) -> Option<()> {
    if range.is_empty() {
        return Some(());
    }
    for axis in [0, 1] {
        let coord = |point: Point<i32>| if axis == 0 { point.x } else { point.y };
        let coord_out = |point: Point<Fixed>| if axis == 0 { point.x } else { point.y };
        let (mut ref1, mut ref2) = (first, second);
        if coord(*points.get(ref1)?) > coord(*points.get(ref2)?) {
            std::mem::swap(&mut ref1, &mut ref2);
        }
        let in1 = Fixed::from_i32(coord(*points.get(ref1)?));
        let in2 = Fixed::from_i32(coord(*points.get(ref2)?));
        let out1 = coord_out(*out.get(ref1)?);
        let out2 = coord_out(*out.get(ref2)?);
        if in1 == in2 && out1 != out2 {
            continue;
        }
        let scale = if in1 != in2 {
            (out2 - out1) / (in2 - in1)
        } else {
            Fixed::ZERO
        };
        let d1 = out1 - in1;
        let d2 = out2 - in2;
        let sources = points.get(range.clone())?;
        let targets = out.get_mut(range.clone())?;
        for (point, target) in sources.iter().zip(targets) {
            let mut value = Fixed::from_i32(coord(*point));
            if value <= in1 {
                value += d1;
            } else if value >= in2 {
                value += d2;
            } else {
                value = out1 + (value - in1) * scale;
            }
            if axis == 0 {
                target.x = value;
            } else {
                target.y = value;
            }
        }
    }
    Some(())
}
