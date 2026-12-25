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

mod loader;
mod path;

use std::fmt::{self, Display, Formatter};

use super::fixed::{F2Dot14, F26Dot6, Fixed, Point};
use super::glyf::{Glyph, Loca};
use super::gvar::Gvar;
use super::hinting::{HintError, Hinting, WORK_LIMIT};
use super::hvar::Hvar;
use super::{FontRef, GlyphId, Hmtx, Location, ReadError, Tag};
use crate::fonts::pen::OutlinePen;
use path::to_path;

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
