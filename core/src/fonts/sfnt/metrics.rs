//! Global and glyph metrics in font units at a variation location, as
//! `skrifa` computes them for `Size::unscaled()`.

use super::fixed::{F2Dot14, Fixed, Point};
use super::glyf::{Glyph, Loca};
use super::gvar::{Gvar, SimpleGlyphPoints, simple_glyph_deltas};
use super::hvar::Hvar;
use super::mvar::Mvar;
use super::os2::Os2;
use super::{FontRef, GlyphId, Hmtx, Location, Tag};
use crate::fonts::pen::ControlBox;
use crate::fonts::ps::CffOutlines;

/// The position and thickness of a line, such as an underline.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Decoration {
    /// The position of the line, relative to the baseline.
    pub offset: f32,
    /// The thickness of the line.
    pub thickness: f32,
}

/// A rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoundingBox {
    /// The left edge.
    pub x_min: f32,
    /// The bottom edge.
    pub y_min: f32,
    /// The right edge.
    pub x_max: f32,
    /// The top edge.
    pub y_max: f32,
}

/// The metrics that apply to all glyphs of a font.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Metrics {
    /// The units per em of `head`, or 0 without `head`.
    pub units_per_em: u16,
    /// The number of glyphs of `maxp`, or 0 without `maxp`.
    pub glyph_count: u16,
    /// Whether `post` marks the glyphs as all of one width.
    pub is_monospace: bool,
    /// The italic angle of `post` in degrees, counterclockwise from the
    /// vertical.
    pub italic_angle: f32,
    /// The distance from the baseline to the top of the line.
    pub ascent: f32,
    /// The distance from the baseline to the bottom of the line, usually
    /// negative.
    pub descent: f32,
    /// The gap between lines.
    pub leading: f32,
    /// The height of capital letters, from `OS/2` version 2.
    pub cap_height: Option<f32>,
    /// The height of lowercase letters, from `OS/2` version 2.
    pub x_height: Option<f32>,
    /// The average width of the glyphs, from `OS/2`.
    pub average_width: Option<f32>,
    /// The largest advance width, from `hhea`.
    pub max_width: Option<f32>,
    /// The underline, from `post`.
    pub underline: Option<Decoration>,
    /// The strikeout line, from `OS/2`.
    pub strikeout: Option<Decoration>,
    /// The box around all glyphs, from `head`.
    pub bounds: Option<BoundingBox>,
}

impl Metrics {
    /// The metrics of `font` at `location`. The line metrics follow
    /// FreeType: the typographic metrics of `OS/2` if it says to use them,
    /// otherwise those of `hhea`, and if these are 0 the typographic or else
    /// the Windows metrics of `OS/2`. `MVAR` varies them.
    pub(super) fn new(font: &FontRef<'_>, location: &Location) -> Self {
        let mut metrics = Self {
            units_per_em: font.head().map_or(0, |head| head.units_per_em()),
            ..Self::default()
        };
        let coords = location.effective_coords();
        if let Ok(head) = font.head() {
            metrics.bounds = Some(BoundingBox {
                x_min: f32::from(head.x_min()),
                y_min: f32::from(head.y_min()),
                x_max: f32::from(head.x_max()),
                y_max: f32::from(head.y_max()),
            });
        }
        if let Ok(maxp) = font.maxp() {
            metrics.glyph_count = maxp.num_glyphs();
        }
        if let Ok(post) = font.post() {
            metrics.is_monospace = post.is_fixed_pitch() != 0;
            metrics.italic_angle = Fixed::from_bits(post.italic_angle()).to_f64() as f32;
            metrics.underline = Some(Decoration {
                offset: f32::from(post.underline_position()),
                thickness: f32::from(post.underline_thickness()),
            });
        }
        if let Ok(hhea) = font.hhea() {
            metrics.max_width = Some(f32::from(hhea.advance_width_max()));
        }
        let os2 = font.os2().ok();
        let mut used_typo_metrics = false;
        if let Some(os2) = &os2 {
            if os2.fs_selection() & Os2::USE_TYPO_METRICS != 0 {
                metrics.ascent = f32::from(os2.s_typo_ascender());
                metrics.descent = f32::from(os2.s_typo_descender());
                metrics.leading = f32::from(os2.s_typo_line_gap());
                used_typo_metrics = true;
            }
            metrics.average_width = Some(f32::from(os2.x_avg_char_width()));
            metrics.cap_height = os2.s_cap_height().map(f32::from);
            metrics.x_height = os2.sx_height().map(f32::from);
            metrics.strikeout = Some(Decoration {
                offset: f32::from(os2.y_strikeout_position()),
                thickness: f32::from(os2.y_strikeout_size()),
            });
        }
        if !used_typo_metrics {
            if let Ok(hhea) = font.hhea() {
                metrics.ascent = f32::from(hhea.ascender());
                metrics.descent = f32::from(hhea.descender());
                metrics.leading = f32::from(hhea.line_gap());
            }
            if metrics.ascent == 0.0
                && metrics.descent == 0.0
                && let Some(os2) = &os2
            {
                if os2.s_typo_ascender() != 0 || os2.s_typo_descender() != 0 {
                    metrics.ascent = f32::from(os2.s_typo_ascender());
                    metrics.descent = f32::from(os2.s_typo_descender());
                    metrics.leading = f32::from(os2.s_typo_line_gap());
                } else {
                    metrics.ascent = f32::from(os2.us_win_ascent());
                    // The Windows descent is positive.
                    metrics.descent = -f32::from(os2.us_win_descent());
                }
            }
        }
        if let Some(mvar) = font.table_data(Tag::new(b"MVAR")).map(Mvar::read)
            && let Ok(mvar) = mvar
            && !coords.is_empty()
        {
            let delta = |tag: &[u8; 4]| {
                mvar.metric_delta(Tag::new(tag), coords)
                    .unwrap_or_default()
                    .to_f64() as f32
            };
            metrics.ascent += delta(b"hasc");
            metrics.descent += delta(b"hdsc");
            metrics.leading += delta(b"hlgp");
            if let Some(cap_height) = &mut metrics.cap_height {
                *cap_height += delta(b"cpht");
            }
            if let Some(x_height) = &mut metrics.x_height {
                *x_height += delta(b"xhgt");
            }
            if let Some(underline) = &mut metrics.underline {
                underline.offset += delta(b"undo");
                underline.thickness += delta(b"unds");
            }
            if let Some(strikeout) = &mut metrics.strikeout {
                strikeout.offset += delta(b"stro");
                strikeout.thickness += delta(b"strs");
            }
        }
        metrics
    }
}

/// The box around the ink of a glyph, in whole font units: its top left
/// corner from the origin of the glyph, its width, and its height, which is
/// negative.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InkBox {
    pub x_bearing: i32,
    pub y_bearing: i32,
    pub width: i32,
    pub height: i32,
}

/// The advance widths and left side bearings of the glyphs of a font at a
/// location: from `hmtx`, varied by `HVAR` or, without it, by the phantom
/// points of `gvar`.
#[derive(Clone, Copy)]
pub struct GlyphMetrics<'a> {
    font: FontRef<'a>,
    glyph_count: u32,
    hmtx: Option<Hmtx<'a>>,
    hvar: Option<Hvar<'a>>,
    vvar: Option<Hvar<'a>>,
    gvar: Option<Gvar<'a>>,
    loca_glyf: Option<(Loca<'a>, &'a [u8])>,
    location: &'a Location,
    coords: &'a [F2Dot14],
}

impl<'a> GlyphMetrics<'a> {
    pub(super) fn new(font: &FontRef<'a>, location: &'a Location) -> Self {
        let table = |tag: &[u8; 4]| font.table_data(Tag::new(tag));
        let loca = font
            .head()
            .ok()
            .and_then(|head| Loca::read(table(b"loca")?, head.index_to_loc_format() == 1).ok());
        Self {
            font: *font,
            glyph_count: font.num_glyphs(),
            hmtx: font.hmtx().ok(),
            hvar: table(b"HVAR").and_then(|data| Hvar::read(data).ok()),
            vvar: table(b"VVAR").and_then(|data| Hvar::read(data).ok()),
            gvar: table(b"gvar").and_then(|data| Gvar::read(data).ok()),
            loca_glyf: loca.zip(table(b"glyf")),
            location,
            coords: location.effective_coords(),
        }
    }

    /// The number of glyphs that `maxp` states, or 0 without one.
    pub fn glyph_count(&self) -> u32 {
        self.glyph_count
    }

    /// The advance width of `glyph`: `None` for a glyph past the glyph
    /// count.
    pub fn advance_width(&self, glyph: GlyphId) -> Option<f32> {
        let id = glyph.to_u32();
        if id >= self.glyph_count {
            return None;
        }
        let mut advance = self
            .hmtx
            .and_then(|hmtx| hmtx.glyph_advance(id))
            .map_or(0, i32::from);
        if let Some(hvar) = &self.hvar {
            // FreeType truncates the deltas of metrics.
            advance += hvar
                .advance_width_delta(id, self.coords)
                .map_or(0, |delta| delta.to_f64() as i32);
        } else if self.gvar.is_some() {
            advance += self.gvar_deltas(id).unwrap_or_default()[1];
        }
        Some(scale(advance))
    }

    /// How far the location moves the advance height of `glyph`: by `VVAR`
    /// or, without it, by the phantom points of `gvar`.
    pub fn advance_height_delta(&self, glyph: GlyphId) -> i32 {
        if self.coords.is_empty() {
            return 0;
        }
        if let Some(vvar) = &self.vvar {
            return vvar
                .advance_width_delta(glyph.to_u32(), self.coords)
                .map_or(0, Fixed::to_i32);
        }
        self.phantom_deltas(glyph.to_u32())
            .map_or(0, |deltas| (deltas[2].y - deltas[3].y).to_i32())
    }

    /// How far `VVAR` moves the vertical origin of `glyph` that `VORG` has.
    pub fn vertical_origin_delta(&self, glyph: GlyphId) -> i32 {
        self.vvar
            .filter(|_| !self.coords.is_empty())
            .and_then(|vvar| vvar.origin_delta(glyph.to_u32(), self.coords).ok())
            .unwrap_or_default()
    }

    /// The vertical origin of a TrueType `glyph` with the top side `bearing`:
    /// its top phantom point. `gvar` moves it along with the outline, and
    /// `VVAR` has no say for such glyphs.
    pub fn top_origin(&self, glyph: GlyphId, bearing: i32) -> Option<i32> {
        let (loca, data) = self.loca_glyf.as_ref()?;
        if glyph.to_u32() >= self.glyph_count {
            return None;
        }
        // An empty glyph starts at the top side bearing, which `gvar` does
        // not move.
        let Some(outline) = loca.glyph(glyph.to_u32(), data).ok()? else {
            return Some(bearing);
        };
        let top = i32::from(outline.bounds()[3]);
        let delta = self
            .phantom_deltas(glyph.to_u32())
            .filter(|_| !self.coords.is_empty())
            .map_or(0, |deltas| deltas[2].y.to_i32());
        Some(top.saturating_add(bearing).saturating_add(delta))
    }

    /// The box around the ink of `glyph`, as HarfRust measures it: from the
    /// header of a TrueType glyph and its left side bearing at the default
    /// location, and from the points of the outline elsewhere and for CFF,
    /// whose box is `cff`. `None` for a glyph past the glyph count or that
    /// cannot be read.
    pub fn ink_box(&self, glyph: GlyphId, cff: Option<&CffOutlines<'_>>) -> Option<InkBox> {
        if glyph.to_u32() >= self.glyph_count {
            return None;
        }
        let bounds = if let Some((loca, data)) = &self.loca_glyf {
            if self.coords.is_empty() {
                let Some(outline) = loca.glyph(glyph.to_u32(), data).ok()? else {
                    return Some(InkBox::default());
                };
                if outline.is_empty() {
                    return Some(InkBox::default());
                }
                let [x_min, x_max, y_min, y_max] = outline.bounds().map(i32::from);
                let x_bearing = self
                    .hmtx
                    .and_then(|hmtx| hmtx.glyph_side_bearing(glyph.to_u32()))
                    .map_or(0, i32::from);
                return Some(InkBox {
                    x_bearing,
                    y_bearing: y_max,
                    width: x_max - x_min,
                    height: y_min - y_max,
                });
            }
            match self.varied_simple_box(glyph) {
                Some(bounds) => bounds,
                None => {
                    let mut bounds = ControlBox::EMPTY;
                    let outline = self.font.glyf_outlines()?.get(glyph)?;
                    outline.draw(self.location, &mut bounds).ok()?;
                    bounds
                }
            }
        } else {
            let mut bounds = ControlBox::EMPTY;
            cff?.draw_at(glyph, None, self.coords, &mut bounds).ok()?;
            bounds
        };
        let Some(bounds) = bounds.finish() else {
            return Some(InkBox::default());
        };
        // Rounded outward, so that the box holds fractional outlines.
        let left = bounds.x_min.floor() as i32;
        let top = bounds.y_max.ceil() as i32;
        Some(InkBox {
            x_bearing: left,
            y_bearing: top,
            width: bounds.x_max.ceil() as i32 - left,
            height: bounds.y_min.floor() as i32 - top,
        })
    }

    /// How far the points of a simple TrueType `glyph` reach at the
    /// location, with the fractions of the deltas that drawing rounds away.
    /// `None` for other glyphs.
    fn varied_simple_box(&self, glyph: GlyphId) -> Option<ControlBox> {
        let gvar = self.gvar.as_ref()?;
        let outline = self.glyf_glyph(glyph)?;
        let [x_min, ..] = outline.bounds().map(i32::from);
        let Glyph::Simple(simple) = outline else {
            return None;
        };
        let id = glyph.to_u32();
        let count = simple.point_count();
        let mut points = vec![Point::default(); count + 4];
        let mut flags = vec![0; count + 4];
        simple
            .read_points(&mut points[..count], &mut flags[..count])
            .ok()?;
        let contours: Vec<u16> = simple.end_points().collect();
        if contours.windows(2).any(|pair| pair[1] < pair[0]) {
            return None;
        }
        let lsb = self
            .hmtx
            .and_then(|hmtx| hmtx.glyph_side_bearing(id))
            .map_or(0, i32::from);
        let advance = self
            .hmtx
            .and_then(|hmtx| hmtx.glyph_advance(id))
            .map_or(0, i32::from);
        points[count] = Point::new(x_min - lsb, 0);
        points[count + 1] = Point::new(x_min - lsb + advance, 0);
        let mut deltas = vec![Point::<Fixed>::default(); count + 4];
        let mut iup = vec![Point::<Fixed>::default(); count + 4];
        let simple_points = SimpleGlyphPoints {
            points: &points,
            flags: &mut flags,
            contours: &contours,
        };
        simple_glyph_deltas(gvar, id, self.coords, simple_points, &mut iup, &mut deltas).ok()?;
        let at = |index: usize| {
            let point = points[index];
            let delta = deltas[index];
            (
                f64::from(point.x) + delta.x.to_f64(),
                f64::from(point.y) + delta.y.to_f64(),
            )
        };
        // Like drawing, the left side bearing point moves to 0.
        let shift = at(count).0;
        let mut bounds = ControlBox::EMPTY;
        for index in 0..count {
            let (x, y) = at(index);
            bounds.add((x - shift) as f32, y as f32);
        }
        Some(bounds)
    }

    fn glyf_glyph(&self, glyph: GlyphId) -> Option<Glyph<'a>> {
        let (loca, data) = self.loca_glyf.as_ref()?;
        loca.glyph(glyph.to_u32(), data).ok()?
    }

    /// The left side bearing of `glyph`: `None` for a glyph past the glyph
    /// count.
    pub fn left_side_bearing(&self, glyph: GlyphId) -> Option<f32> {
        let id = glyph.to_u32();
        if id >= self.glyph_count {
            return None;
        }
        let mut lsb = self
            .hmtx
            .and_then(|hmtx| hmtx.glyph_side_bearing(id))
            .map_or(0, i32::from);
        if let Some(hvar) = &self.hvar {
            lsb += hvar
                .lsb_delta(id, self.coords)
                .map_or(0, |delta| delta.to_f64() as i32);
        } else if self.gvar.is_some() {
            lsb += self.gvar_deltas(id).unwrap_or_default()[0];
        }
        Some(scale(lsb))
    }

    /// The deltas of the left side bearing and the advance width from the
    /// phantom points of `gvar`.
    fn gvar_deltas(&self, glyph: u32) -> Option<[i32; 2]> {
        let deltas = self.phantom_deltas(glyph)?;
        let advance = deltas[1] - deltas[0];
        Some([deltas[0].x.to_i32(), advance.x.to_i32()])
    }

    fn phantom_deltas(&self, glyph: u32) -> Option<[Point<Fixed>; 4]> {
        let (loca, glyf) = self.loca_glyf.as_ref()?;
        self.gvar?
            .phantom_point_deltas(glyf, loca, self.coords, glyph)
            .ok()
            .flatten()
    }
}

/// A metric in font units as FreeType scales it to an unscaled size: with
/// the 16.16 identity factor of 26.6 results.
fn scale(value: i32) -> f32 {
    Fixed::from_bits(0x10000 * 64)
        .mul_div(Fixed::from_bits(value), Fixed::from_bits(64))
        .to_f32()
}
