//! The reference side: parley_engine's analysis, itemization and shaping with
//! the same fallback policy as RentnerPDF (first font of the stack that
//! covers the cluster), converted into [`Cluster`]s.

use std::ops::Range;
use std::sync::Arc;

use fontique::{Blob, CharmapIndex, Collection, CollectionOptions, Synthesis};
use parley_engine::itemize::{Item, Segment};
use parley_engine::shape::{CharCluster, Whitespace};
use parley_engine::{
    Analysis, AnalysisDataSources, AnalysisOptions, Analyzer, BaseDirection, FontData,
    FontInstance, FontInstanceRef, FontSelector, ShapeOptions, ShapedText, Shaper,
};

use crate::Cluster;

struct RegisteredFont {
    instance: FontInstance,
    charmap: CharmapIndex,
}

pub struct ParleyShaper {
    fonts: Vec<RegisteredFont>,
    analyzer: Analyzer,
    analysis: Analysis,
    shaper: Shaper,
    shaped: ShapedText,
}

impl ParleyShaper {
    pub fn new(fonts: &[Vec<u8>]) -> Result<Self, String> {
        let mut collection = Collection::new(CollectionOptions {
            shared: false,
            system_fonts: false,
        });
        let fonts = fonts
            .iter()
            .enumerate()
            .map(|(index, data)| {
                let data: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(data.clone());
                let blob = Blob::new(data);
                let registered = collection.register_fonts(blob.clone(), None);
                let charmap = registered
                    .first()
                    .and_then(|(_, infos)| infos.first())
                    .map(|info| info.charmap_index())
                    .ok_or_else(|| format!("fontique rejected font {index}"))?;
                Ok(RegisteredFont {
                    instance: FontInstance {
                        font: FontData::new(blob, 0),
                        synthesis: Synthesis::default(),
                    },
                    charmap,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            fonts,
            analyzer: Analyzer::new(),
            analysis: Analysis::new(),
            shaper: Shaper::default(),
            shaped: ShapedText::default(),
        })
    }

    /// Shapes `text` with every registered font as fallback stack, in order.
    ///
    /// Parley analyzes one bidi paragraph per call, while UAX #9 (P1) and
    /// RentnerPDF start a new paragraph at every line feed. So each line of
    /// input is shaped on its own, and every line feed becomes a forced-break
    /// cluster without glyphs at the level of the paragraph it ends.
    pub fn shape(&mut self, text: &str, language: Option<&str>, font_size: f32) -> Vec<Cluster> {
        let mut clusters = Vec::new();
        let mut offset = 0;
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                // The previous line ended with a line feed at `offset - 1`.
                offset += 1;
            }
            let level = self.shape_line(line, language, font_size);
            clusters.extend(self.convert().into_iter().map(|mut cluster| {
                cluster.text = cluster.text.start + offset..cluster.text.end + offset;
                cluster
            }));
            offset += line.len();
            if offset < text.len() {
                clusters.push(Cluster {
                    text: offset..offset + 1,
                    glyphs: Vec::new(),
                    advance: 0.0,
                    break_before: false,
                    hard_break: true,
                    hanging: true,
                    level,
                    font: 0,
                });
            }
        }
        clusters
    }

    /// Shapes one bidi paragraph; returns its paragraph level.
    fn shape_line(&mut self, text: &str, language: Option<&str>, font_size: f32) -> u8 {
        self.analyzer.analyze(
            text,
            &AnalysisOptions {
                base_direction: BaseDirection::Auto,
                ..AnalysisOptions::default()
            },
            &mut self.analysis,
            &AnalysisDataSources::default(),
        );
        self.shaped.clear();
        let level = self.analysis.paragraph_level().to_u8();
        let char_count = text.chars().count();
        if char_count == 0 {
            return level;
        }
        let style_indices = vec![0; char_count];
        let stack: Vec<usize> = (0..self.fonts.len()).collect();
        let language = language.and_then(|tag| fontique::Language::parse(tag).ok());
        self.shaper.shape_text(
            text,
            &self.analysis,
            &style_indices,
            [Item {
                char_end: u32::try_from(char_count).unwrap_or(u32::MAX),
                options: ShapeOptions {
                    font_size,
                    point_size: font_size,
                    language,
                    features: &[],
                    variations: &[],
                },
            }],
            StackSelector {
                fonts: &self.fonts,
                stack: &stack,
            },
            false,
            &mut self.shaped,
        );
        level
    }

    /// Copies Parley's runs into clusters, merging Parley's character-level
    /// clusters at grapheme starts (RentnerPDF's clusters are graphemes).
    fn convert(&self) -> Vec<Cluster> {
        let shaped = &self.shaped;
        let mut clusters: Vec<Cluster> = Vec::new();
        for (run_index, run) in shaped.runs().iter().enumerate() {
            let slice = shaped.run_slice(u32::try_from(run_index).unwrap_or(u32::MAX));
            let font = self.font_index(&shaped.fonts()[run.font_index]);
            let first_in_run = clusters.len();
            for cluster_index in slice.shaped_clusters_range() {
                let cluster = shaped.shaped_clusters()[cluster_index as usize];
                let mut glyphs: Vec<u32> = slice
                    .shaped_cluster_glyphs(cluster_index)
                    .map(|glyph| glyph.id)
                    .collect();
                let text: Range<usize> = slice.text_byte_range(cluster.chars_range());
                if !cluster.is_grapheme_start()
                    && clusters.len() > first_in_run
                    && let Some(previous) = clusters.last_mut()
                {
                    if run.bidi_level.is_rtl() {
                        // The later logical cluster paints first.
                        glyphs.append(&mut previous.glyphs);
                        previous.glyphs = glyphs;
                    } else {
                        previous.glyphs.append(&mut glyphs);
                    }
                    previous.text.end = text.end;
                    previous.advance += cluster.advance;
                    continue;
                }
                let whitespace = cluster.whitespace();
                clusters.push(Cluster {
                    text,
                    glyphs,
                    advance: cluster.advance,
                    break_before: cluster_index > 0 && cluster.is_soft_wrap_opportunity_before(),
                    hard_break: whitespace == Whitespace::Newline,
                    hanging: matches!(
                        whitespace,
                        Whitespace::Space
                            | Whitespace::IdeographicSpace
                            | Whitespace::OtherSpaceSeparator
                            | Whitespace::Tab
                            | Whitespace::Newline
                    ),
                    level: run.bidi_level.to_u8(),
                    font,
                });
            }
        }
        clusters
    }

    fn font_index(&self, instance: &FontInstance) -> usize {
        self.fonts
            .iter()
            .position(|font| &font.instance == instance)
            .unwrap_or(usize::MAX)
    }
}

/// RentnerPDF's fallback policy: the first font of the stack that covers the
/// whole cluster, else the first font.
struct StackSelector<'a> {
    fonts: &'a [RegisteredFont],
    stack: &'a [usize],
}

impl FontSelector for StackSelector<'_> {
    fn select_font(
        &mut self,
        _segment: &Segment,
        _options: &ShapeOptions<'_>,
        cluster: &mut CharCluster,
    ) -> Option<FontInstanceRef<'_>> {
        let fonts = self.fonts;
        let covers = |index: usize, cluster: &mut CharCluster| {
            let font = &fonts[index];
            let data = font.instance.font.data.as_ref();
            font.charmap.charmap(data).is_some_and(|map| {
                cluster
                    .calculate_coverage(|c| map.map(c).is_some())
                    .is_complete()
            })
        };
        let chosen = self
            .stack
            .iter()
            .copied()
            .find(|&index| covers(index, cluster))
            .or_else(|| self.stack.first().copied())?;
        Some(fonts[chosen].instance.as_ref())
    }
}
