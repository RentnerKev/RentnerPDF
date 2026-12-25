//! The `gvar` table: per-glyph tuple variations of outline points, and the
//! deltas that they give a glyph at a location.
//!
//! Reading follows `read-fonts` (tuple variation headers, shared tuples,
//! packed point numbers and deltas) and the deltas follow `skrifa`'s
//! TrueType loader, interpolation of untouched points (IUP) included. Where
//! `read-fonts` panics, on a tuple variation header that is cut off within
//! its peak or intermediate tuples, the tuple is taken as inactive.

mod outline;
mod packed;

pub(crate) use outline::{
    HAS_DELTA, SimpleGlyphPoints, composite_glyph_deltas, simple_glyph_deltas,
};
use packed::{DeltaRuns, PackedPoints, count_all_deltas, read_dense_deltas, read_sparse_deltas};

use super::ReadError;
use super::fixed::{F2Dot14, Fixed, Point};
use super::glyf::{Glyph, Loca, USE_MY_METRICS};
use super::read::{Cursor, field, read};

/// The `gvar` table.
#[derive(Clone, Copy)]
pub(crate) struct Gvar<'a>(&'a [u8]);

impl<'a> Gvar<'a> {
    /// version, axisCount, sharedTupleCount, sharedTuplesOffset, glyphCount,
    /// flags and glyphVariationDataArrayOffset.
    const SIZE: usize = 20;

    pub(crate) fn read(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self(data))
    }

    fn axis_count(&self) -> u16 {
        field(self.0, 4)
    }

    fn shared_tuples(&self) -> Result<SharedTuples<'a>, ReadError> {
        let offset: u32 = field(self.0, 8);
        if offset == 0 {
            return Err(ReadError::NullOffset);
        }
        let data = self
            .0
            .get(offset as usize..)
            .ok_or(ReadError::OutOfBounds)?;
        let count: u16 = field(self.0, 6);
        let axis_count = self.axis_count();
        let len = usize::from(count).saturating_mul(usize::from(axis_count) * 2);
        // Tuples that do not fit the table read as tuples without axes.
        Ok(match data.get(..len) {
            Some(tuples) => SharedTuples { tuples, axis_count },
            None => SharedTuples {
                tuples: &[],
                axis_count: 0,
            },
        })
    }

    /// The offset of the variation data of `glyph`, or an error past the
    /// offset array (which reads as empty if it does not fit the table).
    fn data_offset(&self, glyph: usize) -> Result<u32, ReadError> {
        let glyph_count = usize::from(field::<u16>(self.0, 12));
        let long = field::<u16>(self.0, 14) & 1 != 0;
        let size = if long { 4 } else { 2 };
        let end = Self::SIZE + (glyph_count + 1) * size;
        let offsets = self.0.get(Self::SIZE..end).ok_or(ReadError::OutOfBounds)?;
        let at = glyph.checked_mul(size).ok_or(ReadError::OutOfBounds)?;
        if long {
            read::<u32>(offsets, at)
        } else {
            read::<u16>(offsets, at).map(|offset| u32::from(offset) * 2)
        }
        .ok_or(ReadError::OutOfBounds)
    }

    /// The variation data of `glyph`: `None` if it is empty.
    fn data_for_glyph(&self, glyph: u32) -> Result<Option<&'a [u8]>, ReadError> {
        let index = glyph as usize;
        let array: u32 = field(self.0, 16);
        let start = array.checked_add(self.data_offset(index)?);
        let end = array.checked_add(self.data_offset(index.wrapping_add(1))?);
        let (Some(start), Some(end)) = (start, end) else {
            return Err(ReadError::OutOfBounds);
        };
        let range = start as usize..end as usize;
        if range.is_empty() {
            return Ok(None);
        }
        self.0.get(range).map(Some).ok_or(ReadError::OutOfBounds)
    }

    /// The tuple variations of `glyph`.
    pub(crate) fn glyph_variation_data(
        &self,
        glyph: u32,
    ) -> Result<Option<GlyphVariationData<'a>>, ReadError> {
        let shared_tuples = self.shared_tuples()?;
        let axis_count = self.axis_count();
        let Some(data) = self.data_for_glyph(glyph)? else {
            return Ok(None);
        };
        GlyphVariationData::new(data, axis_count, shared_tuples).map(Some)
    }

    /// The deltas of the four phantom points of `glyph` (or of the
    /// component whose metrics it uses), `None` without variation data.
    pub(crate) fn phantom_point_deltas(
        &self,
        glyf: &'a [u8],
        loca: &Loca<'a>,
        coords: &[F2Dot14],
        glyph: u32,
    ) -> Result<Option<[Point<Fixed>; 4]>, ReadError> {
        let (glyph, point_count) = glyph_and_point_count(glyf, loca, glyph, 0)?;
        let mut deltas = [Point::<Fixed>::default(); 4];
        let range = point_count..point_count + 4;
        let Some(data) = self.glyph_variation_data(glyph)? else {
            return Ok(None);
        };
        for (tuple, scalar) in data.active_tuples(coords) {
            for delta in tuple.deltas() {
                let index = usize::from(delta.position);
                if range.contains(&index) {
                    deltas[index - range.start] += delta.apply_scalar(scalar);
                }
            }
        }
        Ok(Some(deltas))
    }
}

/// The glyph whose phantom points carry the metrics of `glyph`, following
/// the last component with `USE_MY_METRICS`, and its number of points (of
/// components for a composite glyph).
fn glyph_and_point_count(
    glyf: &[u8],
    loca: &Loca<'_>,
    glyph: u32,
    depth: usize,
) -> Result<(u32, usize), ReadError> {
    const RECURSION_LIMIT: usize = 64;
    if depth > RECURSION_LIMIT {
        return Err(ReadError::OutOfBounds);
    }
    match loca.glyph(glyph, glyf)? {
        None => Ok((glyph, 0)),
        Some(Glyph::Simple(simple)) => Ok((glyph, simple.point_count())),
        Some(Glyph::Composite(composite)) => {
            let (count, metrics) = composite.component_glyphs().fold(
                (0, None),
                |(count, metrics), (component, flags)| {
                    let preferred = if flags & USE_MY_METRICS != 0 {
                        Some(component)
                    } else {
                        metrics
                    };
                    (count + 1, preferred)
                },
            );
            match metrics {
                Some(component) => {
                    glyph_and_point_count(glyf, loca, u32::from(component), depth + 1)
                }
                None => Ok((glyph, count)),
            }
        }
    }
}

/// The shared peak tuples.
#[derive(Clone, Copy)]
struct SharedTuples<'a> {
    tuples: &'a [u8],
    axis_count: u16,
}

impl<'a> SharedTuples<'a> {
    fn get(&self, index: usize) -> Option<Tuple<'a>> {
        let len = usize::from(self.axis_count) * 2;
        let start = index.checked_mul(len)?;
        self.tuples
            .get(start..)
            .and_then(|rest| rest.get(..len))
            .map(Tuple)
    }
}

/// A tuple of normalized coordinates, one per axis.
#[derive(Clone, Copy)]
struct Tuple<'a>(&'a [u8]);

impl Tuple<'_> {
    fn len(&self) -> usize {
        self.0.len() / 2
    }

    fn get(&self, index: usize) -> Option<F2Dot14> {
        read::<i16>(self.0, index.checked_mul(2)?).map(F2Dot14::from_bits)
    }
}

/// The tuple variations of a glyph.
#[derive(Clone, Copy)]
pub(crate) struct GlyphVariationData<'a> {
    axis_count: u16,
    shared_tuples: SharedTuples<'a>,
    shared_points: Option<PackedPoints<'a>>,
    tuple_count: u16,
    headers: &'a [u8],
    serialized: &'a [u8],
}

impl<'a> GlyphVariationData<'a> {
    /// tupleVariationCount and dataOffset.
    const SIZE: usize = 4;
    const SHARED_POINT_NUMBERS: u16 = 0x8000;

    fn new(
        data: &'a [u8],
        axis_count: u16,
        shared_tuples: SharedTuples<'a>,
    ) -> Result<Self, ReadError> {
        if data.len() < Self::SIZE {
            return Err(ReadError::OutOfBounds);
        }
        let count: u16 = field(data, 0);
        let offset: u16 = field(data, 2);
        if offset == 0 {
            return Err(ReadError::NullOffset);
        }
        let serialized = data
            .get(usize::from(offset)..)
            .ok_or(ReadError::OutOfBounds)?;
        let (shared_points, serialized) = if count & Self::SHARED_POINT_NUMBERS != 0 {
            let (points, rest) = PackedPoints::split_off_front(serialized);
            (Some(points), rest)
        } else {
            (None, serialized)
        };
        Ok(Self {
            axis_count,
            shared_tuples,
            shared_points,
            tuple_count: count & 0x0FFF,
            headers: data.get(Self::SIZE..).unwrap_or_default(),
            serialized,
        })
    }

    /// The tuples that apply at `coords`, with their scalars. The iteration
    /// ends at the first header or data that cannot be read.
    pub(crate) fn active_tuples(
        self,
        coords: &'a [F2Dot14],
    ) -> impl Iterator<Item = (TupleVariation<'a>, Fixed)> + 'a {
        let this = self;
        let mut headers = this.headers;
        let mut remaining = this.tuple_count;
        let mut data_offset = 0usize;
        std::iter::from_fn(move || {
            loop {
                if remaining == 0 {
                    return None;
                }
                remaining -= 1;
                let header = TupleHeader::read(headers, this.axis_count);
                let len = header.as_ref().map_or(0, TupleHeader::len);
                headers = headers.get(len..)?;
                let header = header.ok()?;
                let start = data_offset;
                let end = start.checked_add(usize::from(header.data_size()))?;
                data_offset = end;
                if let Some(scalar) = header.scalar(&this.shared_tuples, coords) {
                    let data = this.serialized.get(start..end)?;
                    return Some((
                        TupleVariation {
                            header,
                            data,
                            shared_points: this.shared_points,
                        },
                        scalar,
                    ));
                }
            }
        })
    }
}

/// A tuple variation header.
#[derive(Clone, Copy)]
struct TupleHeader<'a> {
    /// The header and everything after it.
    data: &'a [u8],
    axis_count: u16,
}

impl<'a> TupleHeader<'a> {
    const EMBEDDED_PEAK_TUPLE: u16 = 0x8000;
    const INTERMEDIATE_REGION: u16 = 0x4000;
    const PRIVATE_POINT_NUMBERS: u16 = 0x2000;

    fn read(data: &'a [u8], axis_count: u16) -> Result<Self, ReadError> {
        if data.len() < 4 {
            return Err(ReadError::OutOfBounds);
        }
        Ok(Self { data, axis_count })
    }

    fn data_size(&self) -> u16 {
        field(self.data, 0)
    }

    fn tuple_index(&self) -> u16 {
        field(self.data, 2)
    }

    fn has(&self, flag: u16) -> bool {
        self.tuple_index() & flag != 0
    }

    /// The size of a tuple of the header.
    fn tuple_len(&self) -> usize {
        usize::from(self.axis_count) * 2
    }

    /// The size of the header with its tuples.
    fn len(&self) -> usize {
        let mut len = 4;
        if self.has(Self::EMBEDDED_PEAK_TUPLE) {
            len += self.tuple_len();
        }
        if self.has(Self::INTERMEDIATE_REGION) {
            len += self.tuple_len() * 2;
        }
        len
    }

    /// The tuple of `len` at `start`; `None` if it is cut off.
    fn tuple(&self, start: usize, len: usize) -> Option<Tuple<'a>> {
        self.data.get(start..start + len).map(Tuple)
    }

    /// The scalar of the tuple at `coords`: `None` if the tuple does not
    /// apply, as `read-fonts` computes it.
    fn scalar(&self, shared: &SharedTuples<'a>, coords: &[F2Dot14]) -> Option<Fixed> {
        let mut scalar = Fixed::ONE;
        let tuple_len = self.tuple_len();
        let embedded = self.has(Self::EMBEDDED_PEAK_TUPLE);
        let peak = if embedded {
            self.tuple(4, tuple_len)?
        } else {
            shared.get(usize::from(self.tuple_index() & 0x0FFF))?
        };
        if peak.len() != usize::from(self.axis_count) {
            return None;
        }
        let intermediate = if self.has(Self::INTERMEDIATE_REGION) {
            let start = if embedded { 4 + tuple_len } else { 4 };
            Some((
                self.tuple(start, tuple_len)?,
                self.tuple(start + tuple_len, tuple_len)?,
            ))
        } else {
            None
        };
        for i in 0..peak.len() {
            let peak = peak.get(i).unwrap_or_default();
            if peak == F2Dot14::ZERO {
                continue;
            }
            let coord = coords.get(i).copied().unwrap_or_default();
            if coord == F2Dot14::ZERO {
                return None;
            }
            if peak == coord {
                continue;
            }
            if let Some((starts, ends)) = &intermediate {
                let start = starts.get(i).unwrap_or_default();
                let end = ends.get(i).unwrap_or_default();
                if coord <= start || coord >= end {
                    return None;
                }
                let (coord, peak) = (coord.to_fixed(), peak.to_fixed());
                if coord < peak {
                    let start = start.to_fixed();
                    scalar = scalar.mul_div(coord - start, peak - start);
                } else {
                    let end = end.to_fixed();
                    scalar = scalar.mul_div(end - coord, end - peak);
                }
            } else {
                if coord < peak.min(F2Dot14::ZERO) || coord > peak.max(F2Dot14::ZERO) {
                    return None;
                }
                scalar = scalar.mul_div(coord.to_fixed(), peak.to_fixed());
            }
        }
        (scalar != Fixed::ZERO).then_some(scalar)
    }
}

/// A tuple variation that applies: its header and serialized data.
#[derive(Clone, Copy)]
pub(crate) struct TupleVariation<'a> {
    header: TupleHeader<'a>,
    data: &'a [u8],
    shared_points: Option<PackedPoints<'a>>,
}

impl<'a> TupleVariation<'a> {
    /// Whether the tuple has a delta for every point (no point numbers).
    fn has_deltas_for_all_points(&self) -> bool {
        if self.header.has(TupleHeader::PRIVATE_POINT_NUMBERS) {
            PackedPoints(self.data).count() == 0
        } else if let Some(shared) = &self.shared_points {
            shared.count() == 0
        } else {
            false
        }
    }

    fn points_and_deltas(&self) -> (PackedPoints<'a>, &'a [u8]) {
        if self.header.has(TupleHeader::PRIVATE_POINT_NUMBERS) {
            PackedPoints::split_off_front(self.data)
        } else {
            (self.shared_points.unwrap_or(PackedPoints(&[])), self.data)
        }
    }

    /// The deltas with their point numbers.
    fn deltas(self) -> impl Iterator<Item = GlyphDelta> + 'a {
        let (points, deltas) = self.points_and_deltas();
        let count = usize::from(points.count());
        let count = if count == 0 {
            count_all_deltas(deltas)
        } else {
            count * 2
        };
        let x_deltas = DeltaRuns::new(Cursor::new(deltas), Some(count / 2));
        let y_deltas = DeltaRuns::new(Cursor::new(deltas), Some(count)).skip_fast(count / 2);
        let mut points = points.iter();
        let first = points.next();
        let mut next_point = usize::from(first.unwrap_or_default());
        let mut points = first.map(|_| points);
        let (mut x_deltas, mut y_deltas) = (x_deltas, y_deltas);
        let mut cur = 0usize;
        std::iter::from_fn(move || {
            let position = loop {
                let position = if let Some(points) = &mut points {
                    if cur > next_point {
                        next_point = usize::from(points.next()?);
                    }
                    next_point
                } else {
                    cur
                };
                if position == cur {
                    break position;
                }
                cur += 1;
            };
            let (x, y) = (x_deltas.next()?, y_deltas.next()?);
            cur += 1;
            Some(GlyphDelta {
                position: position as u16,
                x,
                y,
            })
        })
    }

    /// Adds the scaled deltas of a tuple with a delta for every point.
    fn accumulate_dense_deltas(
        &self,
        deltas: &mut [Point<Fixed>],
        scalar: Fixed,
    ) -> Result<(), ReadError> {
        let (_, packed) = self.points_and_deltas();
        let mut cursor = Cursor::new(packed);
        let scale = |delta: i32| {
            if scalar == Fixed::ONE {
                Fixed::from_i32(delta)
            } else {
                Fixed::from_i32(delta) * scalar
            }
        };
        read_dense_deltas(&mut cursor, deltas, |point, delta| point.x += scale(delta))?;
        read_dense_deltas(&mut cursor, deltas, |point, delta| point.y += scale(delta))?;
        Ok(())
    }

    /// Adds the scaled deltas of a tuple with point numbers and marks the
    /// points that have one.
    fn accumulate_sparse_deltas(
        &self,
        deltas: &mut [Point<Fixed>],
        flags: &mut [u8],
        scalar: Fixed,
    ) -> Result<(), ReadError> {
        let (points, packed) = self.points_and_deltas();
        let mut cursor = Cursor::new(packed);
        let count = usize::from(points.count());
        let scale = |delta: i32| {
            if scalar == Fixed::ONE {
                Fixed::from_i32(delta)
            } else {
                Fixed::from_i32(delta) * scalar
            }
        };
        read_sparse_deltas(&mut cursor, &points, count, |index, delta| {
            if let (Some(point), Some(flag)) = (deltas.get_mut(index), flags.get_mut(index)) {
                point.x += scale(delta);
                *flag |= HAS_DELTA;
            }
        })?;
        read_sparse_deltas(&mut cursor, &points, count, |index, delta| {
            if let Some(point) = deltas.get_mut(index) {
                point.y += scale(delta);
            }
        })?;
        Ok(())
    }
}

/// A delta of a point.
#[derive(Clone, Copy)]
struct GlyphDelta {
    position: u16,
    x: i32,
    y: i32,
}

impl GlyphDelta {
    fn apply_scalar(self, scalar: Fixed) -> Point<Fixed> {
        Point::new(self.x, self.y).map(|delta| Fixed::from_i32(delta) * scalar)
    }
}
