//! Unhinted TrueType (`glyf`) outlines in font or pixel units at a variation
//! location, following the FreeType-style scaler in skrifa.
//!
//! The loader follows `skrifa`'s FreeType-style scaler: a first pass over
//! the glyph and its components sizes the point, contour, flag and delta
//! buffers, a second pass loads the points in 26.6 with each glyph's `gvar`
//! deltas and component transforms and offsets, and the contours are
//! converted to path commands as FreeType's
//! `FT_Outline_Decompose` does. The buffers have the sizes and the reuse of
//! `skrifa`'s, so that malformed glyphs draw the same as well.
//!
//! Differences to `skrifa`:
//! - A font's `VARC` table is not read: such a font is drawn from `glyf`,
//!   where `skrifa` would prefer `VARC`.
//! - The cubic flag of `glyf` points is ignored, as in `skrifa` without the
//!   `spec_next` feature of `read-fonts`.
//! - The first pass gives up (the glyph has no outline) after 2^18 glyphs of
//!   a component tree, where `skrifa` would visit all of an exponentially
//!   large tree; and an outline with more contours than the point limit
//!   cannot be drawn ([`DrawError::TooManyPoints`]), where `skrifa` would
//!   allocate for them and fail while converting the contours.
//! - Overflows wrap where `skrifa` panics in debug builds, and a tuple
//!   variation header cut off within its tuples is inactive where
//!   `read-fonts` panics.

use std::fmt::{self, Display, Formatter};

use super::fixed::{F2Dot14, F26Dot6, Fixed, Point};
use super::glyf::{
    Anchor, CompositeGlyph, Glyph, Loca, ROUND_XY_TO_GRID, SCALED_COMPONENT_OFFSET, SimpleGlyph,
    UNSCALED_COMPONENT_OFFSET, USE_MY_METRICS, WE_HAVE_A_SCALE, WE_HAVE_A_TWO_BY_TWO,
    WE_HAVE_AN_X_AND_Y_SCALE,
};
use super::gvar::{Gvar, SimpleGlyphPoints, composite_glyph_deltas, simple_glyph_deltas};
use super::hinting::{HintError, Hinting, WORK_LIMIT};
use super::hvar::Hvar;
use super::{FontRef, GlyphId, Hmtx, Location, ReadError, Tag};
use crate::fonts::pen::OutlinePen;

/// The phantom points after the points of a glyph: the left and right side
/// and the top and bottom of its metrics.
const PHANTOM_POINT_COUNT: usize = 4;
/// The deepest nesting of components.
const RECURSION_LIMIT: usize = 32;
/// The most points an outline may have.
const MAX_POINTS: usize = u16::MAX as usize;
/// The most glyphs that the first pass visits in a component tree.
const VISIT_LIMIT: usize = 1 << 18;

/// The TrueType outlines of a font.
#[derive(Clone, Copy)]
pub struct GlyfOutlines<'a> {
    loca: Loca<'a>,
    glyf: &'a [u8],
    hmtx: Hmtx<'a>,
    gvar: Option<Gvar<'a>>,
    units_per_em: u16,
    has_hvar: bool,
    /// The typographic ascender and descender of `OS/2`, which place the
    /// vertical phantom points.
    vertical_metrics: [i16; 2],
}

impl<'a> GlyfOutlines<'a> {
    /// The outlines of `font`: `None` if it lacks a `head`, `loca`, `glyf`
    /// or `hmtx` (with `hhea`) table that can be read.
    pub(super) fn new(font: &FontRef<'a>) -> Option<Self> {
        let head = font.head().ok()?;
        let long = head.index_to_loc_format() == 1;
        let loca = Loca::read(font.table_data(Tag::new(b"loca"))?, long).ok()?;
        let glyf = font.table_data(Tag::new(b"glyf"))?;
        let hmtx = font.hmtx().ok()?;
        let gvar = font
            .table_data(Tag::new(b"gvar"))
            .and_then(|data| Gvar::read(data).ok());
        let has_hvar = gvar.is_some()
            && font
                .table_data(Tag::new(b"HVAR"))
                .is_some_and(|data| Hvar::read(data).is_ok());
        let vertical_metrics = font
            .os2()
            .map(|os2| [os2.s_typo_ascender(), os2.s_typo_descender()])
            .unwrap_or_default();
        Some(Self {
            loca,
            glyf,
            hmtx,
            gvar,
            units_per_em: head.units_per_em(),
            has_hvar,
            vertical_metrics,
        })
    }

    /// The outline of `glyph`: `None` if the glyph or one of its components
    /// cannot be read, or its components nest too deep.
    pub fn get(&self, glyph: GlyphId) -> Option<GlyfOutline<'a>> {
        let id = glyph.to_u32();
        let root = self.loca.glyph(id, self.glyf).ok()?;
        let mut sizes = Sizes::default();
        if let Some(root) = &root {
            self.measure(root, &mut sizes, 0, 0).ok()?;
        }
        sizes.points = sizes.points.saturating_add(PHANTOM_POINT_COUNT);
        Some(GlyfOutline {
            outlines: *self,
            glyph: root,
            id,
            sizes,
        })
    }

    /// Adds the points, contours and delta buffers of `glyph` and its
    /// components to `sizes`, as `skrifa`'s `outline_rec`.
    fn measure(
        &self,
        glyph: &Glyph<'a>,
        sizes: &mut Sizes,
        component_depth: usize,
        depth: usize,
    ) -> Result<(), ()> {
        if depth > RECURSION_LIMIT {
            return Err(());
        }
        sizes.visits += 1;
        if sizes.visits > VISIT_LIMIT {
            return Err(());
        }
        match glyph {
            Glyph::Simple(simple) => {
                let points = simple.point_count();
                sizes.max_simple_points = sizes.max_simple_points.max(points + PHANTOM_POINT_COUNT);
                sizes.points = sizes.points.saturating_add(points);
                sizes.contours = sizes.contours.saturating_add(simple.end_points().len());
            }
            Glyph::Composite(composite) => {
                let count = composite.component_glyphs().count() + PHANTOM_POINT_COUNT;
                let depth_with_count = component_depth.saturating_add(count);
                for (component, _) in composite.component_glyphs() {
                    let component = self
                        .loca
                        .glyph(u32::from(component), self.glyf)
                        .map_err(|_| ())?;
                    if let Some(component) = component {
                        self.measure(&component, sizes, depth_with_count, depth + 1)?;
                    }
                }
                sizes.max_component_delta_stack =
                    sizes.max_component_delta_stack.max(depth_with_count);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
impl GlyfOutlines<'_> {
    /// Whether the first pass gives up on the component tree of `glyph`
    /// because it is too large, where `skrifa` would visit all of it.
    pub(super) fn exceeds_visit_limit(&self, glyph: GlyphId) -> bool {
        let Ok(Some(root)) = self.loca.glyph(glyph.to_u32(), self.glyf) else {
            return false;
        };
        let mut sizes = Sizes::default();
        self.measure(&root, &mut sizes, 0, 0).is_err() && sizes.visits > VISIT_LIMIT
    }
}

/// The buffer sizes of an outline.
#[derive(Clone, Copy, Debug, Default)]
struct Sizes {
    /// The points of all simple glyphs, and the phantom points.
    points: usize,
    contours: usize,
    /// The most points of a simple glyph, with its phantom points.
    max_simple_points: usize,
    /// The most component deltas on the stack of nested composites.
    max_component_delta_stack: usize,
    /// The glyphs visited.
    visits: usize,
}

/// The outline of a glyph, ready to be drawn.
#[derive(Clone, Copy)]
pub struct GlyfOutline<'a> {
    outlines: GlyfOutlines<'a>,
    glyph: Option<Glyph<'a>>,
    id: u32,
    sizes: Sizes,
}

impl GlyfOutline<'_> {
    /// Draws the outline at `location` in font units, unhinted. A failure
    /// can follow commands that were drawn already.
    pub fn draw(&self, location: &Location, pen: &mut impl OutlinePen) -> Result<(), DrawError> {
        self.draw_at_size(location, None, None, pen)
    }

    /// Draws the unhinted outline at `location` and `ppem` pixels per em.
    /// A font with zero units per em is drawn in font units.
    pub fn draw_scaled(
        &self,
        location: &Location,
        ppem: f32,
        pen: &mut impl OutlinePen,
    ) -> Result<(), DrawError> {
        let units_per_em = self.outlines.units_per_em;
        let scale = (units_per_em != 0).then(|| {
            Fixed::from_bits((ppem * 64.0) as i32) / Fixed::from_bits(i32::from(units_per_em))
        });
        self.draw_at_size(location, scale, None, pen)
    }

    /// Draw at the default instance using the prepared TrueType instructions.
    pub fn draw_hinted(
        &self,
        hinting: &Hinting,
        pen: &mut impl OutlinePen,
    ) -> Result<(), DrawError> {
        self.draw_at_size(
            &Location::default(),
            Some(hinting.set_size()),
            Some(hinting),
            pen,
        )
    }

    fn draw_at_size(
        &self,
        location: &Location,
        scale: Option<Fixed>,
        hinting: Option<&Hinting>,
        pen: &mut impl OutlinePen,
    ) -> Result<(), DrawError> {
        let glyph = GlyphId::new(self.id);
        if self.sizes.points > MAX_POINTS || self.sizes.contours > MAX_POINTS {
            return Err(DrawError::TooManyPoints(glyph));
        }
        let has_variations = self.outlines.gvar.is_some();
        let delta_len = |len| if has_variations { len } else { 0 };
        let mut loader = Loader {
            outlines: &self.outlines,
            coords: location.effective_coords(),
            scale,
            hinting,
            hint_work: WORK_LIMIT,
            scaled: vec![Point::default(); self.sizes.points],
            unscaled: vec![Point::default(); self.sizes.max_simple_points],
            deltas: vec![Point::default(); delta_len(self.sizes.max_simple_points)],
            iup_buffer: vec![Point::default(); delta_len(self.sizes.max_simple_points)],
            composite_deltas: vec![
                Point::default();
                delta_len(self.sizes.max_component_delta_stack)
            ],
            contours: vec![0; self.sizes.contours],
            flags: vec![0; self.sizes.points],
            point_count: 0,
            contour_count: 0,
            component_delta_count: 0,
            phantom: [Point::default(); PHANTOM_POINT_COUNT],
        };
        loader.load(self.glyph, self.id, 0)?;
        let Loader {
            mut scaled,
            flags,
            contours,
            point_count,
            contour_count,
            phantom,
            ..
        } = loader;
        let points = &mut scaled[..point_count];
        // Move the outline so that the left side bearing point is at 0.
        let shift = phantom[0].x;
        if shift != F26Dot6::ZERO {
            for point in points.iter_mut() {
                point.x = point.x - shift;
            }
        }
        to_path(
            points,
            &flags[..point_count],
            &contours[..contour_count],
            pen,
        )
    }
}

/// Why an outline cannot be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawError {
    /// The glyph data of the glyph or of a component cannot be read.
    Read(ReadError),
    /// The contour end points of a glyph decrease.
    UnorderedContours(GlyphId),
    /// Components nest deeper than 32 levels.
    RecursionLimitExceeded(GlyphId),
    /// The outline has more than 65535 points or contours.
    TooManyPoints(GlyphId),
    /// A component is placed by a point that the glyph or the component
    /// does not have.
    InvalidAnchorPoint(GlyphId, u16),
    /// The components that were loaded need more points or deltas than the
    /// first pass measured, which only malformed glyph data does.
    InsufficientMemory,
    /// A contour ends before it starts or after the last point.
    ContourOrder(usize),
    /// A TrueType instruction could not be executed.
    Hinting(HintError),
}

impl Display for DrawError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(error) => write!(f, "cannot read the glyph data: {error}"),
            Self::UnorderedContours(glyph) => write!(
                f,
                "the contour end points of glyph {} decrease",
                glyph.to_u32()
            ),
            Self::RecursionLimitExceeded(glyph) => write!(
                f,
                "the components of glyph {} nest too deep",
                glyph.to_u32()
            ),
            Self::TooManyPoints(glyph) => {
                write!(f, "glyph {} has too many points", glyph.to_u32())
            }
            Self::InvalidAnchorPoint(glyph, point) => write!(
                f,
                "a component of glyph {} is placed by the missing point {point}",
                glyph.to_u32()
            ),
            Self::InsufficientMemory => f.write_str("the glyph needs more points than measured"),
            Self::Hinting(error) => error.fmt(f),
            Self::ContourOrder(contour) => {
                write!(f, "contour {contour} ends before it starts")
            }
        }
    }
}

impl std::error::Error for DrawError {}

impl From<ReadError> for DrawError {
    fn from(error: ReadError) -> Self {
        Self::Read(error)
    }
}

/// The state of the second pass: the buffers and what is loaded so far.
struct Loader<'o, 'a> {
    outlines: &'o GlyfOutlines<'a>,
    coords: &'o [F2Dot14],
    /// Multiplies font units into the raw bits of 26.6 pixel coordinates.
    scale: Option<Fixed>,
    hinting: Option<&'o Hinting>,
    hint_work: usize,
    /// Outline points in 26.6 font or pixel units.
    scaled: Vec<Point<F26Dot6>>,
    /// The points of the simple glyph being loaded, with its phantom points.
    unscaled: Vec<Point<i32>>,
    deltas: Vec<Point<Fixed>>,
    iup_buffer: Vec<Point<Fixed>>,
    /// The deltas of the components of the composites being loaded.
    composite_deltas: Vec<Point<Fixed>>,
    contours: Vec<u16>,
    flags: Vec<u8>,
    point_count: usize,
    contour_count: usize,
    component_delta_count: usize,
    phantom: [Point<F26Dot6>; PHANTOM_POINT_COUNT],
}

impl<'a> Loader<'_, 'a> {
    fn gvar(&self) -> Option<&Gvar<'a>> {
        self.outlines
            .gvar
            .as_ref()
            .filter(|_| !self.coords.is_empty())
    }

    fn load(&mut self, glyph: Option<Glyph<'a>>, id: u32, depth: usize) -> Result<(), DrawError> {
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

/// A point of a contour with its flags.
#[derive(Clone, Copy)]
struct ContourPoint {
    point: Point<F26Dot6>,
    flags: u8,
}

impl ContourPoint {
    fn is_on_curve(&self) -> bool {
        self.flags & super::glyf::ON_CURVE != 0
    }

    fn x(&self) -> f32 {
        self.point.x.to_f32()
    }

    fn y(&self) -> f32 {
        self.point.y.to_f32()
    }

    /// The point halfway to `other`, with the flags of `other`.
    fn midpoint(&self, other: Self) -> Self {
        Self {
            point: Point::new(
                self.point.x.midpoint(other.point.x),
                self.point.y.midpoint(other.point.y),
            ),
            flags: other.flags,
        }
    }
}

/// Draws the contours as `FT_Outline_Decompose`: a contour starts at its
/// first on-curve point (the last point, or the middle of the last and the
/// first point, when the first is off the curve), and two off-curve points
/// in a row have an on-curve point between them. All points are quadratic,
/// since the cubic flag is not read.
fn to_path(
    points: &[Point<F26Dot6>],
    flags: &[u8],
    contours: &[u16],
    pen: &mut impl OutlinePen,
) -> Result<(), DrawError> {
    let mut start = 0;
    for (index, &end) in contours.iter().enumerate() {
        let end = usize::from(end);
        if end < start || end >= points.len() {
            return Err(DrawError::ContourOrder(index));
        }
        let contour = flags
            .get(start..=end)
            .ok_or(DrawError::ContourOrder(index))?
            .iter()
            .zip(&points[start..=end])
            .map(|(&flags, &point)| ContourPoint { point, flags });
        start = end + 1;
        draw_contour(contour, pen);
    }
    Ok(())
}

fn draw_contour(
    contour: impl ExactSizeIterator<Item = ContourPoint> + Clone,
    pen: &mut impl OutlinePen,
) {
    let mut points = contour.clone();
    let Some(first) = points.clone().next() else {
        return;
    };
    let Some(last) = points.clone().last() else {
        return;
    };
    let mut count = points.len();
    let start = if first.is_on_curve() {
        points.next();
        count -= 1;
        first
    } else if last.is_on_curve() {
        // Start at the last point, which then does not end the contour.
        count -= 1;
        last
    } else {
        last.midpoint(first)
    };
    pen.move_to(start.x(), start.y());
    let mut pending: Option<ContourPoint> = None;
    for point in points.take(count) {
        pending = emit(pending, point, pen);
    }
    if let Some(control) = pending {
        pen.quad_to(control.x(), control.y(), start.x(), start.y());
    }
    pen.close();
}

/// Draws up to `point`, after a pending off-curve point; returns the point
/// that is pending then.
fn emit(
    pending: Option<ContourPoint>,
    point: ContourPoint,
    pen: &mut impl OutlinePen,
) -> Option<ContourPoint> {
    match (pending, point.is_on_curve()) {
        (None, true) => {
            pen.line_to(point.x(), point.y());
            None
        }
        (None, false) => Some(point),
        (Some(control), true) => {
            pen.quad_to(control.x(), control.y(), point.x(), point.y());
            None
        }
        (Some(control), false) => {
            let middle = control.midpoint(point);
            pen.quad_to(control.x(), control.y(), middle.x(), middle.y());
            Some(point)
        }
    }
}
