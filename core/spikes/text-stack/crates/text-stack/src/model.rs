//! Variant-independent shaping output.
//!
//! Both variants produce a [`ShapedParagraph`]. The line breaker, the page
//! fragmenter and the PDF adapter only see this model, so the comparison is
//! about the front end (analysis, bidi, fallback, shaping) alone.

use std::ops::Range;

/// Index into the [`FontLibrary`](crate::fonts::FontLibrary).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FontId(pub u32);

/// One positioned glyph, in points at the run's font size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub id: u32,
    pub advance: f32,
    pub x_offset: f32,
    pub y_offset: f32,
}

/// A shaped run: constant font, size and bidi level.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub font: FontId,
    pub font_size: f32,
    /// Resolved bidi embedding level (odd = right-to-left).
    pub level: u8,
    /// ISO 15924 script tag, for diagnostics.
    pub script: [u8; 4],
    /// Clusters of this run, in logical order.
    pub clusters: Range<usize>,
    pub ascent: f32,
    pub descent: f32,
}

impl Run {
    pub fn is_rtl(&self) -> bool {
        self.level % 2 == 1
    }
}

/// The smallest unit that can be placed on a line without reshaping.
///
/// A cluster maps a contiguous byte range of the paragraph text to the glyphs
/// shaped from it. This mapping feeds ToUnicode/ActualText, copy/paste and
/// tagging in the PDF writer.
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    /// Byte range in the paragraph text.
    pub text: Range<usize>,
    /// Glyphs of this cluster in paint (left-to-right) order.
    pub glyphs: Range<usize>,
    pub advance: f32,
    pub run: usize,
    /// UAX #14 soft wrap opportunity before this cluster.
    pub break_before: bool,
    /// Mandatory break after this cluster (hard line break).
    pub mandatory_break_after: bool,
    /// The cluster is white space that hangs at a line end.
    pub is_space: bool,
}

/// A paragraph shaped by one of the variants.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapedParagraph {
    pub text: String,
    /// Paragraph embedding level (0 = left-to-right).
    pub base_level: u8,
    /// Runs in logical order.
    pub runs: Vec<Run>,
    /// Clusters in logical order; they tile `text` without gaps.
    pub clusters: Vec<Cluster>,
    pub glyphs: Vec<Glyph>,
}

impl ShapedParagraph {
    pub fn cluster_glyphs(&self, cluster: &Cluster) -> &[Glyph] {
        &self.glyphs[cluster.glyphs.clone()]
    }

    pub fn width(&self, clusters: Range<usize>) -> f32 {
        self.clusters[clusters].iter().map(|c| c.advance).sum()
    }

    /// Checks the cluster-to-text contract: clusters tile the text in logical
    /// order, every cluster belongs to its run and has valid glyph indices.
    pub fn validate(&self) -> Result<(), String> {
        let mut expected_start = 0;
        for (index, cluster) in self.clusters.iter().enumerate() {
            if cluster.text.start != expected_start || cluster.text.end <= cluster.text.start {
                return Err(format!(
                    "cluster {index} covers {:?}, expected start {expected_start}",
                    cluster.text
                ));
            }
            if !self.text.is_char_boundary(cluster.text.start)
                || !self.text.is_char_boundary(cluster.text.end)
            {
                return Err(format!("cluster {index} splits a character"));
            }
            let run = self
                .runs
                .get(cluster.run)
                .ok_or_else(|| format!("cluster {index} has no run"))?;
            if !run.clusters.contains(&index) {
                return Err(format!("cluster {index} is outside run {}", cluster.run));
            }
            if cluster.glyphs.end > self.glyphs.len() {
                return Err(format!("cluster {index} has invalid glyphs"));
            }
            expected_start = cluster.text.end;
        }
        if expected_start != self.text.len() {
            return Err(format!(
                "clusters end at {expected_start}, text has {} bytes",
                self.text.len()
            ));
        }
        Ok(())
    }
}

/// Paragraph-level style input for the shapers.
#[derive(Clone, Debug)]
pub struct ParagraphStyle<'a> {
    pub font_size: f32,
    /// Font stack: primary font first, then fallbacks in priority order.
    pub fonts: &'a [FontId],
    /// Color emoji font, preferred for emoji-presentation clusters.
    pub emoji_font: Option<FontId>,
    /// BCP 47 language tag.
    pub language: &'a str,
    /// Force a base direction; `None` detects it from the first strong character.
    pub rtl: Option<bool>,
}

/// A paragraph shaper: one implementation per variant.
pub trait ParagraphShaper {
    fn name(&self) -> &'static str;
    fn shape(&mut self, text: &str, style: &ParagraphStyle<'_>) -> ShapedParagraph;
    /// Shapes a hyphen (U+2010, else U+002D) in `font` for hyphenated line ends.
    fn hyphen_glyph(&mut self, font: FontId, font_size: f32) -> Option<Glyph>;

    /// Hyphen glyph for every run of `paragraph`.
    fn hyphen_glyphs(&mut self, paragraph: &ShapedParagraph) -> Vec<Option<Glyph>> {
        let mut cache: Vec<(FontId, f32, Option<Glyph>)> = Vec::new();
        paragraph
            .runs
            .iter()
            .map(|run| {
                if let Some(&(_, _, glyph)) = cache
                    .iter()
                    .find(|(font, size, _)| *font == run.font && *size == run.font_size)
                {
                    return glyph;
                }
                let glyph = self.hyphen_glyph(run.font, run.font_size);
                cache.push((run.font, run.font_size, glyph));
                glyph
            })
            .collect()
    }
}
