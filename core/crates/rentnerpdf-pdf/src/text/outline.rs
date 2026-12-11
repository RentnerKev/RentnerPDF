//! Glyph outlines as paths in single precision, and the drawing of outline glyphs.
//!
//! Outlines are collected and transformed in `f32`, with the rules of the path builder the
//! output has always used (a second move replaces the first, a drawing command after a close
//! starts at the last move, a path of one move is empty), because the coordinates that are
//! written are the single-precision results rounded to three decimals.
//!
//! [`GlyphOutlines`] reads TrueType, CFF and CFF2 outlines at the font's
//! variation instance. Fonts with only VARC outlines use the legacy backend.

use std::fmt::{self, Display, Formatter};

use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::DrawSettings;

use super::GlyphId;
use super::font::Font;
use crate::geometry::{BezPath, Point};
use crate::matrix::{Bounds, Matrix};
use crate::pen::OutlinePen;
use crate::ps;
use crate::sfnt;
use crate::surface::Surface;

/// The outlines of the glyphs of a font at a location.
pub(crate) enum GlyphOutlines<'a> {
    /// TrueType outlines.
    Glyf(sfnt::GlyfOutlines<'a>, &'a sfnt::Location),
    /// OpenType CFF or CFF2 outlines.
    Cff(ps::CffOutlines<'a>, &'a sfnt::Location),
    /// Remaining outline formats.
    Skrifa(
        Box<skrifa::outline::OutlineGlyphCollection<'a>>,
        LocationRef<'a>,
    ),
}

impl<'a> GlyphOutlines<'a> {
    /// The outlines of the font at its location; `None` only if the font cannot be read
    /// again.
    pub(crate) fn new(font: &'a Font) -> Option<Self> {
        let tables = font.tables()?;
        let outlines = if let Some(outlines) = tables.glyf_outlines() {
            Self::Glyf(outlines, font.location())
        } else if let Some(outlines) = ps::CffOutlines::new(&tables) {
            Self::Cff(outlines, font.location())
        } else {
            Self::Skrifa(
                Box::new(font.font_ref()?.outline_glyphs()),
                font.location_ref(),
            )
        };
        Some(outlines)
    }

    /// The outline of a glyph; `None` for a glyph without one.
    pub(crate) fn get(&self, glyph: GlyphId) -> Option<OutlineGlyph<'_>> {
        Some(match self {
            Self::Glyf(outlines, location) => OutlineGlyph::Glyf(outlines.get(glyph)?, location),
            Self::Cff(outlines, location) => {
                if glyph.to_u32() >= outlines.glyph_count() {
                    return None;
                }
                OutlineGlyph::Cff(outlines, location, glyph)
            }
            Self::Skrifa(outlines, location) => {
                OutlineGlyph::Skrifa(Box::new(outlines.get(glyph.to_skrifa())?), *location)
            }
        })
    }
}

/// The outline of a glyph at a location.
pub(crate) enum OutlineGlyph<'a> {
    Glyf(sfnt::GlyfOutline<'a>, &'a sfnt::Location),
    Cff(&'a ps::CffOutlines<'a>, &'a sfnt::Location, GlyphId),
    Skrifa(Box<skrifa::outline::OutlineGlyph<'a>>, LocationRef<'a>),
}

impl OutlineGlyph<'_> {
    /// Draws the outline in font units, unhinted. A failure can follow commands that were
    /// drawn already.
    pub(crate) fn draw(&self, pen: &mut impl OutlinePen) -> Result<(), DrawError> {
        match self {
            Self::Glyf(outline, location) => outline.draw(location, pen).map_err(DrawError::Glyf),
            Self::Cff(outlines, location, glyph) => outlines
                .draw_at(*glyph, None, location.coords(), pen)
                .map(|_| ())
                .map_err(DrawError::Cff),
            Self::Skrifa(outline, location) => outline
                .draw(
                    DrawSettings::unhinted(Size::unscaled(), *location),
                    &mut SkrifaPen(pen),
                )
                .map(|_| ())
                .map_err(DrawError::Skrifa),
        }
    }
}

/// Why an outline cannot be drawn.
#[derive(Debug)]
pub(crate) enum DrawError {
    Glyf(sfnt::DrawError),
    Cff(ps::Error),
    Skrifa(skrifa::outline::DrawError),
}

impl Display for DrawError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Glyf(error) => error.fmt(f),
            Self::Cff(error) => error.fmt(f),
            Self::Skrifa(error) => error.fmt(f),
        }
    }
}

/// A pen as `skrifa` draws with it.
struct SkrifaPen<'p, P>(&'p mut P);

impl<P: OutlinePen> skrifa::outline::OutlinePen for SkrifaPen<'_, P> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to(cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.0.close();
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

/// A finished outline: at least two segments and finite coordinates.
#[derive(Clone, Debug)]
pub(crate) struct OutlinePath {
    segs: Vec<Seg>,
}

impl OutlinePath {
    /// A rectangle, clockwise from the top-left corner.
    pub(crate) fn from_bounds(bounds: Bounds) -> Self {
        Self {
            segs: vec![
                Seg::Move(bounds.left, bounds.top),
                Seg::Line(bounds.right, bounds.top),
                Seg::Line(bounds.right, bounds.bottom),
                Seg::Line(bounds.left, bounds.bottom),
                Seg::Close,
            ],
        }
    }

    /// The box around all points, control points included.
    pub(crate) fn bounds(&self) -> Option<Bounds> {
        bounds_of(&self.segs)
    }

    /// The outline with the transform applied; `None` if the result is not finite.
    pub(crate) fn transform(self, matrix: Matrix) -> Option<Self> {
        if matrix.is_identity() {
            return Some(self);
        }
        let map = |x: f32, y: f32| matrix.map(x, y);
        let segs: Vec<Seg> = self
            .segs
            .into_iter()
            .map(|seg| match seg {
                Seg::Move(x, y) => {
                    let (x, y) = map(x, y);
                    Seg::Move(x, y)
                }
                Seg::Line(x, y) => {
                    let (x, y) = map(x, y);
                    Seg::Line(x, y)
                }
                Seg::Quad(a, b, c, d) => {
                    let (a, b) = map(a, b);
                    let (c, d) = map(c, d);
                    Seg::Quad(a, b, c, d)
                }
                Seg::Cubic(a, b, c, d, e, f) => {
                    let (a, b) = map(a, b);
                    let (c, d) = map(c, d);
                    let (e, f) = map(e, f);
                    Seg::Cubic(a, b, c, d, e, f)
                }
                Seg::Close => Seg::Close,
            })
            .collect();
        bounds_of(&segs)?;
        Some(Self { segs })
    }

    /// The path in the geometry types; the values are exactly the single-precision ones.
    pub(crate) fn to_bez_path(&self) -> BezPath {
        let point = |x: f32, y: f32| Point::new(f64::from(x), f64::from(y));
        let mut path = BezPath::new();
        for seg in &self.segs {
            match *seg {
                Seg::Move(x, y) => path.move_to(point(x, y)),
                Seg::Line(x, y) => path.line_to(point(x, y)),
                Seg::Quad(a, b, c, d) => path.quad_to(point(a, b), point(c, d)),
                Seg::Cubic(a, b, c, d, e, f) => {
                    path.curve_to(point(a, b), point(c, d), point(e, f));
                }
                Seg::Close => path.close_path(),
            }
        }
        path
    }
}

fn bounds_of(segs: &[Seg]) -> Option<Bounds> {
    let mut bounds: Option<Bounds> = None;
    let mut add = |x: f32, y: f32| {
        let point = Bounds::from_ltrb(x, y, x, y);
        match &mut bounds {
            Some(bounds) => bounds.expand(&point),
            None => bounds = Some(point),
        }
    };
    for seg in segs {
        match *seg {
            Seg::Move(x, y) | Seg::Line(x, y) => add(x, y),
            Seg::Quad(a, b, c, d) => {
                add(a, b);
                add(c, d);
            }
            Seg::Cubic(a, b, c, d, e, f) => {
                add(a, b);
                add(c, d);
                add(e, f);
            }
            Seg::Close => {}
        }
    }
    bounds.filter(|b| {
        [b.left, b.top, b.right, b.bottom]
            .iter()
            .all(|value| value.is_finite())
            && (b.right - b.left).is_finite()
            && (b.bottom - b.top).is_finite()
    })
}

/// Collects the outline that a font draws into an [`OutlinePath`].
#[derive(Default)]
pub(crate) struct OutlineBuilder {
    segs: Vec<Seg>,
    last_move: Option<(f32, f32)>,
    move_required: bool,
}

impl OutlineBuilder {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn finish(self) -> Option<OutlinePath> {
        // A path of one move draws nothing.
        if self.segs.len() < 2 {
            return None;
        }
        bounds_of(&self.segs)?;
        Some(OutlinePath { segs: self.segs })
    }

    fn move_to_point(&mut self, x: f32, y: f32) {
        if let Some(Seg::Move(..)) = self.segs.last() {
            if let Some(last) = self.segs.last_mut() {
                *last = Seg::Move(x, y);
            }
            self.last_move = Some((x, y));
        } else {
            self.last_move = Some((x, y));
            self.move_required = false;
            self.segs.push(Seg::Move(x, y));
        }
    }

    fn inject_move_if_needed(&mut self) {
        if self.move_required {
            let (x, y) = self.last_move.unwrap_or((0.0, 0.0));
            self.move_to_point(x, y);
        }
    }
}

impl OutlinePen for OutlineBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.move_to_point(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.inject_move_if_needed();
        self.segs.push(Seg::Line(x, y));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.inject_move_if_needed();
        self.segs.push(Seg::Quad(cx0, cy0, x, y));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.inject_move_if_needed();
        self.segs.push(Seg::Cubic(cx0, cy0, cx1, cy1, x, y));
    }

    fn close(&mut self) {
        if !matches!(self.segs.last(), None | Some(Seg::Close)) {
            self.segs.push(Seg::Close);
        }
        self.move_required = true;
    }
}

/// `skrifa` draws colour glyphs with the same builder.
impl skrifa::outline::OutlinePen for OutlineBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        OutlinePen::move_to(self, x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        OutlinePen::line_to(self, x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        OutlinePen::quad_to(self, cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        OutlinePen::curve_to(self, cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        OutlinePen::close(self);
    }
}

/// The outline of a glyph in font units at the location of the font.
pub(crate) fn glyph_path(font: &Font, glyph: GlyphId) -> Option<OutlinePath> {
    let outlines = GlyphOutlines::new(font)?;
    let mut builder = OutlineBuilder::new();
    if let Some(outline) = outlines.get(glyph) {
        outline.draw(&mut builder).ok()?;
    }
    builder.finish()
}

/// Draws an outline glyph as a path with the current fill and stroke of the surface.
pub(crate) fn draw_glyph(
    font: &Font,
    glyph: GlyphId,
    base_transform: Matrix,
    surface: &mut Surface<'_>,
) -> Option<()> {
    let path = glyph_path(font, glyph)?.transform(base_transform)?;
    surface.draw_path(&path.to_bez_path());
    Some(())
}
