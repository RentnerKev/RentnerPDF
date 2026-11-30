//! Fonts registered from bytes and single-run shaping with harfrust.
//!
//! Phase 1 step 2 adds segmentation, bidi, font fallback and line breaking on
//! top of this module (D-04).

use std::ops::Range;
use std::sync::Arc;

use harfrust::{Buffer, Font, ShapeOptions, ShaperFont};

use crate::error::{Error, ErrorCode};

/// Index of a registered font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FontId(usize);

/// One parsed font: the shaping view and the PDF writer's view share the bytes.
pub(crate) struct FontFace {
    shaper: Font,
    pub(crate) pdf: krilla::text::Font,
    /// Ascender and descender per em, both positive.
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
}

#[derive(Default)]
pub(crate) struct FontRegistry {
    faces: Vec<FontFace>,
}

impl FontRegistry {
    /// Parses and registers a TrueType or OpenType font (first face of a collection).
    pub(crate) fn register(&mut self, data: Vec<u8>) -> Result<FontId, Error> {
        let id = FontId(self.faces.len());
        let invalid = || {
            Error::new(
                ErrorCode::UnsupportedFont,
                format!("font {} is not a valid TrueType or OpenType font", id.0),
            )
        };
        let data = Arc::new(data);
        let shared: Arc<dyn AsRef<[u8]> + Send + Sync> = data.clone();
        let shaper = Font::new(shared, 0).ok_or_else(invalid)?;
        let pdf = krilla::text::Font::new(krilla::Data::from(data), 0).ok_or_else(invalid)?;
        let metrics = shaper.metrics();
        let line = if metrics.use_typo_metrics {
            metrics.typo_line.or(metrics.hhea_line)
        } else {
            metrics.hhea_line.or(metrics.typo_line)
        };
        let units_per_em = f32::from(metrics.units_per_em.max(1));
        let (ascent, descent) = line.map_or((0.8, 0.2), |line| {
            (
                line.ascender.to_f32() / units_per_em,
                line.descender.to_f32().abs() / units_per_em,
            )
        });
        self.faces.push(FontFace {
            shaper,
            pdf,
            ascent,
            descent,
        });
        Ok(id)
    }

    /// The font used when nothing selects another one: the first registered.
    pub(crate) fn default_font(&self) -> Option<FontId> {
        (!self.faces.is_empty()).then_some(FontId(0))
    }

    pub(crate) fn face(&self, id: FontId) -> Option<&FontFace> {
        self.faces.get(id.0)
    }
}

/// A positioned glyph; lengths are per em, so they scale with the font size.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShapedGlyph {
    pub(crate) id: u32,
    /// Byte range of the glyph's cluster in the shaped text.
    pub(crate) text: Range<usize>,
    pub(crate) advance: f32,
    pub(crate) x_offset: f32,
    pub(crate) y_offset: f32,
}

/// Shapes `text` as one run with script and direction guessed from its content.
pub(crate) fn shape(face: &FontFace, text: &str) -> Result<Vec<ShapedGlyph>, Error> {
    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    harfrust::shape(
        &ShaperFont::new(&face.shaper),
        &mut buffer,
        ShapeOptions::new(),
    )
    .map_err(|error| Error::new(ErrorCode::Internal, format!("shaping failed: {error:?}")))?;

    let units_per_em = f32::from(face.shaper.units_per_em().max(1));
    let infos = buffer.glyph_infos();
    let positions = buffer.glyph_positions();
    // A glyph's text is its cluster up to the next cluster start, in logical
    // order; this also holds for right-to-left runs in visual glyph order.
    let mut starts: Vec<usize> = infos.iter().map(|info| info.cluster as usize).collect();
    starts.sort_unstable();
    starts.dedup();
    let end_of = |start: usize| {
        let next = starts.partition_point(|&value| value <= start);
        starts.get(next).copied().unwrap_or(text.len())
    };
    Ok(infos
        .iter()
        .zip(positions)
        .map(|(info, position)| {
            let start = info.cluster as usize;
            ShapedGlyph {
                id: info.glyph_id,
                text: start..end_of(start),
                advance: position.x_advance as f32 / units_per_em,
                x_offset: position.x_offset as f32 / units_per_em,
                y_offset: position.y_offset as f32 / units_per_em,
            }
        })
        .collect())
}
