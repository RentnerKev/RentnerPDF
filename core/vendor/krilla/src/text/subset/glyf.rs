use kurbo::{BezPath, CubicBez, Point};
use skrifa::instance::Size;
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::GlyphId;
use write_fonts::dump_table;
use write_fonts::tables::glyf::SimpleGlyph;

use super::{
    copy_metrics, glyph_count, i16_at, required, set_u16, u16_at, u32_at, Error, GlyphRemapper,
    Metric,
};
use crate::text::font::Font;

pub(super) struct Outlines {
    pub(super) glyf: Vec<u8>,
    pub(super) loca: Vec<u8>,
    pub(super) long_loca: bool,
    pub(super) metrics: Vec<Metric>,
    pub(super) maxp: Vec<u8>,
}

pub(super) fn copy(font: &Font, glyphs: &mut GlyphRemapper) -> Result<Outlines, Error> {
    let source = required(font, b"glyf", "glyf")?;
    let loca = required(font, b"loca", "loca")?;
    let head = required(font, b"head", "head")?;
    let long = match u16_at(head, 50) {
        Some(0) => false,
        Some(1) => true,
        _ => return Err(Error::Table("head")),
    };
    let count = usize::try_from(font.num_glyphs()).map_err(|_| Error::Size)?;
    let positions = (0..=count)
        .map(|index| {
            if long {
                u32_at(loca, index * 4).map(|offset| offset as usize)
            } else {
                u16_at(loca, index * 2).map(|offset| usize::from(offset) * 2)
            }
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(Error::Table("loca"))?;
    if !positions.is_sorted() || positions[count] > source.len() {
        return Err(Error::Table("loca"));
    }

    let glyph_bytes = |id: u16| {
        let id = usize::from(id);
        source.get(*positions.get(id)?..*positions.get(id + 1)?)
    };

    // Follow every composite once. New component IDs are appended after the
    // requested IDs, so glyphs already referenced in the PDF retain their CIDs.
    let mut cursor = 0;
    while let Some(&id) = glyphs.glyphs.get(cursor) {
        let bytes = glyph_bytes(id).ok_or(Error::Glyph(id))?;
        for component in components(bytes, id) {
            let (_, child) = component?;
            if usize::from(child) >= count {
                return Err(Error::Glyph(child));
            }
            glyphs.remap(child);
        }
        cursor += 1;
    }

    let mut builder = GlyfBuilder::new(glyphs.glyphs.len());
    for &id in &glyphs.glyphs {
        let bytes = glyph_bytes(id).ok_or(Error::Glyph(id))?;
        builder.add(bytes, |output| {
            for component in components(bytes, id) {
                let (offset, source) = component?;
                let target = glyphs.get(source).ok_or(Error::Glyph(source))?;
                set_u16(output, offset, target).ok_or(Error::Glyph(id))?;
            }
            Ok(())
        })?;
    }

    let mut maxp = required(font, b"maxp", "maxp")?.to_vec();
    set_u16(&mut maxp, 4, glyph_count(glyphs)?).ok_or(Error::Table("maxp"))?;
    builder.finish(copy_metrics(font, glyphs)?, maxp)
}

fn components(glyph: &[u8], id: u16) -> impl Iterator<Item = Result<(usize, u16), Error>> + '_ {
    let mut next = i16_at(glyph, 0)
        .filter(|&contours| contours < 0)
        .map(|_| 10);
    std::iter::from_fn(move || {
        let start = next.take()?;
        let read = || {
            let flags = u16_at(glyph, start)?;
            let child = u16_at(glyph, start + 2)?;
            let arguments = if flags & 1 == 0 { 2 } else { 4 };
            let transform = match flags & 0x00C8 {
                0x0000 => 0,
                0x0008 => 2,
                0x0040 => 4,
                0x0080 => 8,
                _ => return None,
            };
            let end = start + 4 + arguments + transform;
            (end <= glyph.len()).then_some((flags, child, end))
        };
        let Some((flags, child, end)) = read() else {
            return Some(Err(Error::Glyph(id)));
        };
        if flags & 0x20 != 0 {
            next = Some(end);
        }
        Some(Ok((start + 2, child)))
    })
}

pub(super) fn instantiate(font: &Font, glyphs: &GlyphRemapper) -> Result<Outlines, Error> {
    let mut builder = GlyfBuilder::new(glyphs.glyphs.len());
    let mut metrics = Vec::with_capacity(glyphs.glyphs.len());
    let mut max_points = 0;
    let mut max_contours = 0;

    for &id in &glyphs.glyphs {
        let glyph_id = GlyphId::new(u32::from(id));
        let mut path = Outline::default();
        if let Some(glyph) = font.outline_glyphs().get(glyph_id) {
            glyph
                .draw(
                    DrawSettings::unhinted(Size::unscaled(), font.location_ref()),
                    &mut path,
                )
                .map_err(|_| Error::Glyph(id))?;
        }
        let advance = font
            .glyph_metrics()
            .advance_width(glyph_id)
            .ok_or(Error::Glyph(id))?;
        if path.path.is_empty() {
            builder.add(&[], |_| Ok(()))?;
            metrics.push((advance.round() as u16, 0));
        } else {
            let simple = SimpleGlyph::from_bezpath(&path.path).map_err(|_| Error::Glyph(id))?;
            max_points = max_points.max(simple.contours.iter().map(|contour| contour.len()).sum());
            max_contours = max_contours.max(simple.contours.len());
            // The hmtx bearing is derived from the rounded outline. Renderers
            // shift the glyph if its xMin and bearing disagree.
            metrics.push((advance.round() as u16, simple.bbox.x_min));
            let bytes = dump_table(&simple).map_err(|_| Error::Glyph(id))?;
            builder.add(&bytes, |_| Ok(()))?;
        }
    }

    let mut maxp = vec![0; 32];
    maxp[..4].copy_from_slice(&0x0001_0000_u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&glyph_count(glyphs)?.to_be_bytes());
    maxp[6..8].copy_from_slice(
        &u16::try_from(max_points)
            .map_err(|_| Error::Size)?
            .to_be_bytes(),
    );
    maxp[8..10].copy_from_slice(
        &u16::try_from(max_contours)
            .map_err(|_| Error::Size)?
            .to_be_bytes(),
    );
    maxp[14..16].copy_from_slice(&1_u16.to_be_bytes());
    builder.finish(metrics, maxp)
}

struct GlyfBuilder {
    bytes: Vec<u8>,
    offsets: Vec<u32>,
}

impl GlyfBuilder {
    fn new(glyphs: usize) -> Self {
        Self {
            bytes: Vec::new(),
            offsets: Vec::with_capacity(glyphs + 1),
        }
    }

    fn add(
        &mut self,
        data: &[u8],
        patch: impl FnOnce(&mut [u8]) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let length = self.bytes.len();
        self.offsets
            .push(u32::try_from(length).map_err(|_| Error::Size)?);
        self.bytes.extend_from_slice(data);
        patch(&mut self.bytes[length..])?;
        if self.bytes.len() % 2 != 0 {
            self.bytes.push(0);
        }
        Ok(())
    }

    fn finish(mut self, metrics: Vec<Metric>, maxp: Vec<u8>) -> Result<Outlines, Error> {
        let end = u32::try_from(self.bytes.len()).map_err(|_| Error::Size)?;
        self.offsets.push(end);
        let long_loca = end / 2 > u32::from(u16::MAX);
        let loca = if long_loca {
            self.offsets
                .into_iter()
                .flat_map(u32::to_be_bytes)
                .collect()
        } else {
            self.offsets
                .into_iter()
                .flat_map(|offset| ((offset / 2) as u16).to_be_bytes())
                .collect()
        };
        Ok(Outlines {
            glyf: self.bytes,
            loca,
            long_loca,
            metrics,
            maxp,
        })
    }
}

#[derive(Default)]
struct Outline {
    path: BezPath,
    current: Point,
    start: Point,
}

impl OutlinePen for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let point = Point::from((x, y));
        self.path.move_to(point);
        self.current = point;
        self.start = point;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let point = Point::from((x, y));
        self.path.line_to(point);
        self.current = point;
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let point = Point::from((x, y));
        self.path.quad_to((cx, cy), point);
        self.current = point;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let end = Point::from((x, y));
        let curve = CubicBez::new(self.current, (x1, y1), (x2, y2), end);
        for (_, _, quad) in curve.to_quads(0.025) {
            self.path.quad_to(quad.p1, quad.p2);
        }
        self.current = end;
    }

    fn close(&mut self) {
        self.path.close_path();
        self.current = self.start;
    }
}
