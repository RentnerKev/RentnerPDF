//! Option C: `parley_engine` for analysis, bidi, itemization and shaping.
//!
//! Parley calls our [`FontSelector`] once per character cluster; the fallback
//! policy (font stack, emoji preference) is ours and identical to option B.
//! Only `fontique`'s charmap index is used, not its collection matching.

use std::sync::Arc;

use fontique::{Blob, CharmapIndex, Collection, CollectionOptions, Synthesis};
use parley_engine::itemize::{Item, Segment};
use parley_engine::shape::{CharCluster, Whitespace};
use parley_engine::{
    Analysis, AnalysisDataSources, AnalysisOptions, Analyzer, BaseDirection, FontData,
    FontInstance, FontInstanceRef, FontSelector, ShapeOptions, ShapedText, Shaper,
};

use crate::fonts::FontLibrary;
use crate::model::{Cluster, FontId, Glyph, ParagraphShaper, ParagraphStyle, Run, ShapedParagraph};

struct RegisteredFont {
    instance: FontInstance,
    charmap: CharmapIndex,
}

/// Reusable Parley engine state; scratch buffers are kept between paragraphs.
pub struct ParleyShaper {
    /// Merge Parley's character clusters into grapheme clusters (default).
    pub merge_graphemes: bool,
    fonts: Vec<RegisteredFont>,
    analyzer: Analyzer,
    analysis: Analysis,
    shaper: Shaper,
    shaped: ShapedText,
    style_indices: Vec<u16>,
}

impl ParleyShaper {
    pub fn new(library: &FontLibrary) -> Self {
        let mut collection = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        });
        let fonts = library
            .files()
            .iter()
            .map(|file| {
                let data: Arc<dyn AsRef<[u8]> + Send + Sync> = file.data.clone();
                let blob = Blob::new(data);
                let registered = collection.register_fonts(blob.clone(), None);
                let charmap = registered
                    .first()
                    .and_then(|(_, infos)| infos.first())
                    .map(|info| info.charmap_index())
                    .unwrap_or_else(|| panic!("fontique rejected {}", file.name));
                RegisteredFont {
                    instance: FontInstance {
                        font: FontData::new(blob, 0),
                        synthesis: Synthesis::default(),
                    },
                    charmap,
                }
            })
            .collect();
        Self {
            merge_graphemes: true,
            fonts,
            analyzer: Analyzer::new(),
            analysis: Analysis::new(),
            shaper: Shaper::default(),
            shaped: ShapedText::default(),
            style_indices: Vec::new(),
        }
    }

    fn font_id(&self, instance: &FontInstance) -> FontId {
        let index = self
            .fonts
            .iter()
            .position(|font| &font.instance == instance)
            .expect("Parley returned a font that was not registered");
        FontId(index as u32)
    }
}

/// Fallback policy shared with option B: emoji clusters prefer the emoji font,
/// then the first font of the stack that covers the whole cluster wins.
struct StackSelector<'a> {
    fonts: &'a [RegisteredFont],
    stack: &'a [FontId],
    emoji: Option<FontId>,
}

impl FontSelector for StackSelector<'_> {
    fn select_font(
        &mut self,
        _segment: &Segment,
        _options: &ShapeOptions<'_>,
        cluster: &mut CharCluster,
    ) -> Option<FontInstanceRef<'_>> {
        let fonts = self.fonts;
        let covers = |id: FontId, cluster: &mut CharCluster| {
            let font = &fonts[id.0 as usize];
            let data = font.instance.font.data.as_ref();
            font.charmap.charmap(data).is_some_and(|map| {
                cluster
                    .calculate_coverage(|c| map.map(c).is_some())
                    .is_complete()
            })
        };
        let emoji = self
            .emoji
            .filter(|&id| cluster.is_emoji() && covers(id, cluster));
        let chosen = emoji
            .or_else(|| self.stack.iter().copied().find(|&id| covers(id, cluster)))
            .unwrap_or(self.stack[0]);
        Some(fonts[chosen.0 as usize].instance.as_ref())
    }
}

impl ParagraphShaper for ParleyShaper {
    fn name(&self) -> &'static str {
        "parley_engine"
    }

    fn shape(&mut self, text: &str, style: &ParagraphStyle<'_>) -> ShapedParagraph {
        if !self.shape_engine_only(text, style) {
            return ShapedParagraph::default();
        }
        self.convert(text)
    }

    fn hyphen_glyph(&mut self, font: FontId, font_size: f32) -> Option<Glyph> {
        let registered = &self.fonts[font.0 as usize];
        let charmap = registered
            .charmap
            .charmap(registered.instance.font.data.as_ref())?;
        let hyphen = ['\u{2010}', '-']
            .into_iter()
            .find(|&c| charmap.map(c).is_some())?;
        let text = hyphen.to_string();
        let style = ParagraphStyle {
            font_size,
            fonts: &[font],
            emoji_font: None,
            language: "und",
            rtl: Some(false),
        };
        let shaped = self.shape(&text, &style);
        (shaped.glyphs.len() == 1).then(|| shaped.glyphs[0])
    }
}

impl ParleyShaper {
    /// Runs Parley's analysis and shaping without converting the result into
    /// our model (benchmark baseline). Returns `false` for empty text.
    pub fn shape_engine_only(&mut self, text: &str, style: &ParagraphStyle<'_>) -> bool {
        let base_direction = match style.rtl {
            None => BaseDirection::Auto,
            Some(true) => BaseDirection::Rtl,
            Some(false) => BaseDirection::Ltr,
        };
        self.analyzer.analyze(
            text,
            &AnalysisOptions {
                base_direction,
                ..AnalysisOptions::default()
            },
            &mut self.analysis,
            &AnalysisDataSources::default(),
        );
        let char_count = text.chars().count();
        if char_count == 0 {
            return false;
        }
        self.style_indices.clear();
        self.style_indices.resize(char_count, 0);
        let language = fontique::Language::parse(style.language).ok();
        let selector = StackSelector {
            fonts: &self.fonts,
            stack: style.fonts,
            emoji: style.emoji_font,
        };
        self.shaper.shape_text(
            text,
            &self.analysis,
            &self.style_indices,
            [Item {
                char_end: char_count as u32,
                options: ShapeOptions {
                    font_size: style.font_size,
                    point_size: style.font_size,
                    language,
                    features: &[],
                    variations: &[],
                },
            }],
            selector,
            false,
            &mut self.shaped,
        );
        true
    }

    /// Copies Parley's shaped text into the variant-independent model.
    fn convert(&self, text: &str) -> ShapedParagraph {
        let shaped = &self.shaped;
        let mut paragraph = ShapedParagraph {
            text: text.to_owned(),
            base_level: self.analysis.paragraph_level().to_u8(),
            ..ShapedParagraph::default()
        };
        for (run_index, run) in shaped.runs().iter().enumerate() {
            let slice = shaped.run_slice(run_index as u32);
            let first_cluster = paragraph.clusters.len();
            for cluster_index in slice.shaped_clusters_range() {
                let cluster = shaped.shaped_clusters()[cluster_index as usize];
                let glyph_start = paragraph.glyphs.len();
                paragraph
                    .glyphs
                    .extend(
                        slice
                            .shaped_cluster_glyphs(cluster_index)
                            .map(|glyph| Glyph {
                                id: glyph.id,
                                advance: glyph.advance,
                                x_offset: glyph.x,
                                // Parley stores y-down offsets; the model uses font (y-up) direction.
                                y_offset: -glyph.y,
                            }),
                    );
                let text_range = slice.text_byte_range(cluster.chars_range());
                // Parley shapes with character-level clusters. Merge them into
                // grapheme clusters so the PDF gets one ActualText span per
                // grapheme (marks keep their logical order on extraction).
                if self.merge_graphemes
                    && !cluster.is_grapheme_start()
                    && paragraph.clusters.len() > first_cluster
                    && let Some(previous) = paragraph.clusters.last_mut()
                {
                    let added = paragraph.glyphs.len() - glyph_start;
                    if run.bidi_level.is_rtl() {
                        // The later logical cluster paints first (to the left).
                        paragraph.glyphs[previous.glyphs.start..].rotate_right(added);
                    }
                    previous.text.end = text_range.end;
                    previous.glyphs.end = paragraph.glyphs.len();
                    previous.advance += cluster.advance;
                    continue;
                }
                let whitespace = cluster.whitespace();
                paragraph.clusters.push(Cluster {
                    text: text_range,
                    glyphs: glyph_start..paragraph.glyphs.len(),
                    advance: cluster.advance,
                    run: run_index,
                    break_before: cluster_index > 0 && cluster.is_soft_wrap_opportunity_before(),
                    mandatory_break_after: whitespace == Whitespace::Newline,
                    is_space: matches!(
                        whitespace,
                        Whitespace::Space
                            | Whitespace::IdeographicSpace
                            | Whitespace::OtherSpaceSeparator
                            | Whitespace::Tab
                    ),
                });
            }
            let script = run.script.to_bytes();
            paragraph.runs.push(Run {
                font: self.font_id(&shaped.fonts()[run.font_index]),
                font_size: run.font_size,
                level: run.bidi_level.to_u8(),
                script,
                clusters: first_cluster..paragraph.clusters.len(),
                ascent: run.font_metrics.ascent,
                descent: run.font_metrics.descent,
            });
        }
        paragraph
    }
}
