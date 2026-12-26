use crate::geometry::{Affine, BezPath, Point, Rect, Vec2};
use crate::interpreter::font::{BfString, Glyph, GlyphRun, WritingMode};
use crate::interpreter::syntax::object::{Dict, String as PdfString};
use crate::interpreter::{
    BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask,
};

use super::{Collector, Error, MAX_REGION_BYTES};

const MAX_SOURCE_TEXT_BYTES: usize = 200_000;
const MAX_MARK_DEPTH: usize = 128;
const EM: f64 = 1000.0;

#[derive(Clone, Copy)]
struct Geometry {
    top: Point,
    tangent: Vec2,
    width: f64,
    height: f64,
}

impl Geometry {
    fn glyph(transform: Affine, glyph: &Glyph<'_>, mode: WritingMode) -> Option<Self> {
        let [a, b, c, d, x, y] = transform.as_coeffs();
        let tx = Vec2::new(a, b);
        let up = Vec2::new(c, d);
        let origin = Point::new(x, y);
        let tx_len = tx.hypot();
        let up_len = up.hypot();
        let (top, axis, axis_len, width, height) = match mode {
            WritingMode::Horizontal => {
                let advance = match glyph {
                    Glyph::Outline(glyph) => glyph.advance_width(),
                    Glyph::Type3(glyph) => glyph.advance_width(),
                };
                let advance = advance
                    .filter(|width| width.is_finite() && *width >= 0.0)
                    .map_or(500.0, f64::from)
                    .max(0.01);
                // Mirrored text starts at its bottom edge, so that it runs
                // from its first glyph to its last.
                let is_mirrored = tx.cross(up) > 0.0;
                let edge = if is_mirrored { -0.2 } else { 0.8 };
                (
                    origin + up * (edge * EM),
                    tx,
                    tx_len,
                    tx_len * advance,
                    up_len * EM,
                )
            }
            WritingMode::Vertical => (
                origin - tx * (0.5 * EM) + up * (0.5 * EM),
                -up,
                up_len,
                up_len * EM,
                tx_len * EM,
            ),
        };
        let tangent = axis / axis_len;
        (top.is_finite()
            && tangent.x.is_finite()
            && tangent.y.is_finite()
            && width.is_finite()
            && height.is_finite()
            && width > 0.0
            && height > 0.0)
            .then_some(Self {
                top,
                tangent,
                width,
                height,
            })
    }

    fn rect(self) -> Rect {
        Rect::new(
            self.top.x,
            self.top.y,
            self.top.x + self.width,
            self.top.y + self.height,
        )
    }

    fn angle(self) -> f64 {
        self.tangent.y.atan2(self.tangent.x).to_degrees()
    }
}

struct Line {
    geometry: Geometry,
    text: String,
    clusters: Vec<usize>,
    reversed: bool,
}

impl Line {
    fn new(geometry: Geometry, reversed: bool) -> Self {
        Self {
            geometry,
            text: String::new(),
            clusters: Vec::new(),
            reversed,
        }
    }

    fn offset(&self, glyph: Geometry) -> Option<f64> {
        let delta = glyph.top - self.geometry.top;
        let along = self.geometry.tangent.dot(delta);
        let cross = self.geometry.tangent.cross(delta).abs();
        let height = self.geometry.height.max(glyph.height);
        // Keep nearby glyphs/kerning together while splitting columns and rows.
        (self.geometry.tangent.dot(glyph.tangent) > 0.999
            && cross <= height * 0.28
            && along >= -height * 0.25
            && along <= self.geometry.width + height * 1.5)
            .then_some(along)
    }

    fn push(&mut self, glyph: Geometry, offset: f64, text: &str) -> Result<(), Error> {
        if self.text.len().saturating_add(text.len()).saturating_add(1) > MAX_REGION_BYTES {
            return Err(Error::Limit);
        }
        if !self.text.is_empty()
            && offset - self.geometry.width > glyph.height * 0.20
            && !self.text.ends_with(char::is_whitespace)
            && !text.starts_with(char::is_whitespace)
        {
            if self.reversed {
                self.clusters.push(self.text.len());
            }
            self.text.push(' ');
        }
        if self.reversed {
            self.clusters.push(self.text.len());
        }
        self.text.push_str(text);
        self.geometry.width = self.geometry.width.max(offset + glyph.width);
        self.geometry.height = self.geometry.height.max(glyph.height);
        Ok(())
    }

    fn finish(self, collector: &mut Collector) -> Result<(), Error> {
        let text = if self.reversed {
            let mut end = self.text.len();
            let mut logical = String::with_capacity(end);
            for start in self.clusters.into_iter().rev() {
                logical.push_str(&self.text[start..end]);
                end = start;
            }
            logical
        } else {
            self.text
        };
        collector.text(text, self.geometry.rect(), self.geometry.angle())
    }
}

enum Mark {
    Actual {
        text: String,
        geometry: Option<Geometry>,
    },
    Reversed,
    Other,
}

#[derive(Default)]
pub(super) struct Extractor {
    collector: Collector,
    line: Option<Line>,
    marks: Vec<Mark>,
    actual_index: Option<usize>,
    reversed_depth: usize,
    source_bytes: usize,
    exceeded: bool,
}

impl Extractor {
    pub(super) fn finish(mut self) -> Result<Collector, Error> {
        if self.exceeded {
            return Err(Error::Limit);
        }
        while !self.marks.is_empty() {
            self.end_mark()?;
        }
        self.flush()?;
        Ok(self.collector)
    }

    fn flush(&mut self) -> Result<(), Error> {
        if let Some(line) = self.line.take() {
            line.finish(&mut self.collector)?;
        }
        Ok(())
    }

    fn glyph(&mut self, glyph: &Glyph<'_>, geometry: Geometry) -> Result<(), Error> {
        if let Some(index) = self.actual_index
            && let Some(Mark::Actual {
                geometry: covered, ..
            }) = self.marks.get_mut(index)
        {
            if let Some(first) = covered {
                let delta = geometry.top - first.top;
                // A positioned mark can precede its base in an ActualText span.
                // Extend both ends so the logical run also covers the base glyph.
                let along = first.tangent.dot(delta);
                let across = first.tangent.cross(delta);
                let normal = Vec2::new(-first.tangent.y, first.tangent.x);
                first.top += first.tangent * along.min(0.0) + normal * across.min(0.0);
                first.width = first.width.max(along + geometry.width) - along.min(0.0);
                first.height = first.height.max(across + geometry.height) - across.min(0.0);
            } else {
                *covered = Some(geometry);
            }
            return Ok(());
        }

        let unicode = glyph.as_unicode().unwrap_or(BfString::Char('\u{FFFD}'));
        let mut bytes = [0; 4];
        let value = match &unicode {
            BfString::Char(c) => c.encode_utf8(&mut bytes),
            BfString::String(text) => text.as_str(),
        };
        if let Some(line) = &mut self.line
            && let Some(offset) = line.offset(geometry)
        {
            return line.push(geometry, offset, value);
        }
        self.flush()?;
        let reversed = self.reversed_depth > 0;
        let mut line = Line::new(geometry, reversed);
        line.push(geometry, 0.0, value)?;
        self.line = Some(line);
        Ok(())
    }

    fn end_mark(&mut self) -> Result<(), Error> {
        let index = self.marks.len().saturating_sub(1);
        match self.marks.pop() {
            Some(Mark::Actual {
                text,
                geometry: Some(geometry),
            }) => {
                if self.actual_index == Some(index) {
                    self.actual_index = None;
                }
                self.collector.text(text, geometry.rect(), geometry.angle())
            }
            Some(Mark::Actual { .. }) => {
                if self.actual_index == Some(index) {
                    self.actual_index = None;
                }
                Ok(())
            }
            Some(Mark::Reversed) => {
                self.reversed_depth = self.reversed_depth.saturating_sub(1);
                self.flush()
            }
            _ => Ok(()),
        }
    }
}

impl<'a> Device<'a> for Extractor {
    fn is_text_only(&self) -> bool {
        true
    }

    fn accept_text(&mut self, bytes: usize) -> bool {
        self.source_bytes = self.source_bytes.saturating_add(bytes);
        self.exceeded |= self.source_bytes > MAX_SOURCE_TEXT_BYTES;
        !self.exceeded
    }

    fn observe_text(&mut self, run: &GlyphRun<'_, 'a>, transform: Affine) {
        if self.exceeded {
            return;
        }
        for glyph in run.glyphs() {
            if let Some(geometry) =
                Geometry::glyph(transform * glyph.transform(), glyph, run.writing_mode())
                && self.glyph(glyph, geometry).is_err()
            {
                self.exceeded = true;
                return;
            }
        }
    }

    fn stop_requested(&self) -> bool {
        self.exceeded
    }

    fn begin_marked_content(&mut self, tag: &[u8], properties: Option<&Dict<'_>>) {
        if self.exceeded {
            return;
        }
        if self.marks.len() >= MAX_MARK_DEPTH {
            self.exceeded = true;
            return;
        }
        let mark = if self.actual_index.is_some() {
            Mark::Other
        } else if let Some(actual) =
            properties.and_then(|dict| dict.get::<PdfString<'_>>(b"ActualText"))
        {
            if actual.as_bytes().len() > MAX_REGION_BYTES {
                self.exceeded = true;
                return;
            }
            self.actual_index = Some(self.marks.len());
            Mark::Actual {
                text: crate::pdf::syntax::decode_text(actual.as_bytes()),
                geometry: None,
            }
        } else if tag == b"ReversedChars" {
            self.reversed_depth += 1;
            Mark::Reversed
        } else {
            Mark::Other
        };
        if !matches!(mark, Mark::Other) && self.flush().is_err() {
            self.exceeded = true;
        }
        self.marks.push(mark);
    }

    fn end_marked_content(&mut self) {
        if self.exceeded {
            return;
        }
        if self.end_mark().is_err() {
            self.exceeded = true;
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {}
    fn draw_rect(&mut self, _: &Rect, _: DrawProps<'_>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_clip_rect(&mut self, _: &Rect) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode) {}
    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, '_>, _: DrawProps<'_>, _: &DrawMode) {}
    fn draw_image(&mut self, _: Image<'_, '_>, _: ImageDrawProps<'_>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
