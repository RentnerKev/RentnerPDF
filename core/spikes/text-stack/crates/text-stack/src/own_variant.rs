//! Option B: own pipeline on harfrust + read-fonts/skrifa + ICU4X + unicode-bidi.
//!
//! Itemization is by (bidi level, script), font fallback by grapheme against
//! the paragraph's font stack, then one harfrust call per font run with the
//! neighboring text as shaping context.

mod analysis;

use std::collections::HashMap;
use std::ops::Range;
use std::str::FromStr;
use std::sync::Arc;

use harfrust::{Buffer, Direction, Font, Language, ShapeOptions, ShapePlan, ShaperFont, Tag};
use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size};

use crate::fonts::FontLibrary;
use crate::model::{Cluster, FontId, Glyph, ParagraphShaper, ParagraphStyle, Run, ShapedParagraph};
use analysis::{TextAnalysis, is_coverage_neutral};

struct OwnFont {
    font: Font,
    units_per_em: f32,
    /// Ascent and descent per em (both positive).
    ascent: f32,
    descent: f32,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct PlanKey {
    font: FontId,
    script: [u8; 4],
    rtl: bool,
    language: String,
}

pub struct OwnShaper {
    fonts: Vec<OwnFont>,
    plans: HashMap<PlanKey, ShapePlan>,
    analysis: TextAnalysis,
    buffer: Buffer,
}

impl OwnShaper {
    pub fn new(library: &FontLibrary) -> Self {
        let fonts = library
            .files()
            .iter()
            .map(|file| {
                let data: Arc<dyn AsRef<[u8]> + Send + Sync> = file.data.clone();
                let font = Font::new(data, 0)
                    .unwrap_or_else(|| panic!("read-fonts rejected {}", file.name));
                let font_ref = skrifa::FontRef::new(&file.data)
                    .unwrap_or_else(|error| panic!("skrifa rejected {}: {error}", file.name));
                let metrics = font_ref.metrics(Size::unscaled(), LocationRef::default());
                let units_per_em = f32::from(metrics.units_per_em);
                OwnFont {
                    font,
                    units_per_em,
                    ascent: metrics.ascent.abs() / units_per_em,
                    descent: metrics.descent.abs() / units_per_em,
                }
            })
            .collect();
        Self {
            fonts,
            plans: HashMap::new(),
            analysis: TextAnalysis::default(),
            buffer: Buffer::new(),
        }
    }

    fn covers(&self, id: FontId, chars: &[char]) -> bool {
        let charmap = self.fonts[id.0 as usize].font.charmap();
        chars
            .iter()
            .filter(|&&c| !is_coverage_neutral(c))
            .all(|&c| charmap.map_unicode(c).is_some())
    }

    /// Same policy as option C: emoji clusters prefer the emoji font, then the
    /// first font of the stack that covers the whole grapheme wins.
    fn select_font(&self, chars: &[char], emoji: bool, style: &ParagraphStyle<'_>) -> FontId {
        if emoji
            && let Some(id) = style.emoji_font
            && self.covers(id, chars)
        {
            return id;
        }
        style
            .fonts
            .iter()
            .copied()
            .find(|&id| self.covers(id, chars))
            .unwrap_or(style.fonts[0])
    }
}

impl ParagraphShaper for OwnShaper {
    fn name(&self) -> &'static str {
        "own (harfrust)"
    }

    fn shape(&mut self, text: &str, style: &ParagraphStyle<'_>) -> ShapedParagraph {
        self.analysis.analyze(text, style.rtl);
        let mut paragraph = ShapedParagraph {
            text: text.to_owned(),
            base_level: self.analysis.base_level,
            ..ShapedParagraph::default()
        };
        let chars: Vec<char> = text.chars().collect();
        let count = chars.len();

        // Itemize into segments of constant bidi level and script.
        let mut segment_start = 0;
        while segment_start < count {
            let level = self.analysis.levels[segment_start];
            let script = self.analysis.scripts[segment_start];
            let mut segment_end = segment_start + 1;
            while segment_end < count
                && self.analysis.levels[segment_end] == level
                && self.analysis.scripts[segment_end] == script
            {
                segment_end += 1;
            }

            // Font fallback per grapheme, merged into font runs.
            let mut run_start = segment_start;
            let mut run_font = None;
            let mut grapheme_start = segment_start;
            while grapheme_start < segment_end {
                let mut grapheme_end = grapheme_start + 1;
                while grapheme_end < segment_end && !self.analysis.grapheme_start[grapheme_end] {
                    grapheme_end += 1;
                }
                let font = self.select_font(
                    &chars[grapheme_start..grapheme_end],
                    self.analysis.emoji_start[grapheme_start],
                    style,
                );
                if run_font.is_some_and(|current| current != font) {
                    self.shape_run(
                        &mut paragraph,
                        run_font.unwrap_or(font),
                        run_start..grapheme_start,
                        level,
                        script,
                        style,
                    );
                    run_start = grapheme_start;
                }
                run_font = Some(font);
                grapheme_start = grapheme_end;
            }
            if let Some(font) = run_font {
                self.shape_run(
                    &mut paragraph,
                    font,
                    run_start..segment_end,
                    level,
                    script,
                    style,
                );
            }
            segment_start = segment_end;
        }
        paragraph
    }

    fn hyphen_glyph(&mut self, font: FontId, font_size: f32) -> Option<Glyph> {
        let hyphen = ['\u{2010}', '-']
            .into_iter()
            .find(|&c| self.covers(font, &[c]))?;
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

impl OwnShaper {
    /// Shapes the characters `chars` (indices) with one font and appends the
    /// run and its clusters (logical order) to `paragraph`.
    fn shape_run(
        &mut self,
        paragraph: &mut ShapedParagraph,
        font_id: FontId,
        chars: Range<usize>,
        level: u8,
        script: [u8; 4],
        style: &ParagraphStyle<'_>,
    ) {
        let text = paragraph.text.as_str();
        let bytes = self.analysis.offsets[chars.start]..self.analysis.offsets[chars.end];
        let rtl = level % 2 == 1;
        let direction = if rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        let harf_script = harfrust::Script::from_iso15924_tag(Tag::new(&script));
        let language = Language::from_str(style.language).ok();
        let font = &self.fonts[font_id.0 as usize];
        let key = PlanKey {
            font: font_id,
            script,
            rtl,
            language: style.language.to_owned(),
        };
        let plan = self.plans.entry(key).or_insert_with(|| {
            ShapePlan::new(&font.font, direction, harf_script, language.as_ref(), &[])
        });

        let buffer = &mut self.buffer;
        buffer.clear();
        buffer.push_str(&text[bytes.clone()]);
        buffer.set_pre_context(&text[..bytes.start]);
        buffer.set_post_context(&text[bytes.end..]);
        buffer.set_direction(direction);
        buffer.set_script(harf_script);
        buffer.set_language(language);
        let shaper_font = ShaperFont::new(&font.font);
        harfrust::shape(&shaper_font, buffer, ShapeOptions::new().plan(Some(plan)))
            .unwrap_or_else(|error| panic!("harfrust failed: {error:?}"));

        // harfrust returns glyphs in visual order; walk them logically and
        // group by cluster value (byte offset relative to the run).
        let scale = style.font_size / font.units_per_em;
        let infos = buffer.glyph_infos();
        let positions = buffer.glyph_positions();
        let mut order: Vec<usize> = (0..infos.len()).collect();
        if rtl {
            order.reverse();
        }
        let run_index = paragraph.runs.len();
        let first_cluster = paragraph.clusters.len();
        let mut index = 0;
        while index < order.len() {
            let cluster_value = infos[order[index]].cluster;
            let glyph_start = paragraph.glyphs.len();
            let mut advance = 0.0;
            while index < order.len() && infos[order[index]].cluster == cluster_value {
                let glyph = order[index];
                let position = &positions[glyph];
                let glyph_advance = position.x_advance as f32 * scale;
                advance += glyph_advance;
                paragraph.glyphs.push(Glyph {
                    id: infos[glyph].glyph_id,
                    advance: glyph_advance,
                    x_offset: position.x_offset as f32 * scale,
                    y_offset: position.y_offset as f32 * scale,
                });
                index += 1;
            }
            if rtl {
                // Keep glyphs inside a cluster in paint order.
                paragraph.glyphs[glyph_start..].reverse();
            }
            let start = bytes.start + cluster_value as usize;
            let end = order.get(index).map_or(bytes.end, |&next| {
                bytes.start + infos[next].cluster as usize
            });
            let first_char = self
                .analysis
                .offsets
                .binary_search(&start)
                .expect("cluster starts on a character boundary");
            let last = text[start..end].chars().next_back();
            let first = text[start..end].chars().next();
            paragraph.clusters.push(Cluster {
                text: start..end,
                glyphs: glyph_start..paragraph.glyphs.len(),
                advance,
                run: run_index,
                break_before: self.analysis.break_before[first_char],
                mandatory_break_after: matches!(last, Some('\n' | '\r' | '\u{2028}' | '\u{2029}')),
                is_space: matches!(first, Some(c) if is_hanging_space(c)),
            });
        }
        paragraph.runs.push(Run {
            font: font_id,
            font_size: style.font_size,
            level,
            script,
            clusters: first_cluster..paragraph.clusters.len(),
            ascent: font.ascent * style.font_size,
            descent: font.descent * style.font_size,
        });
    }
}

fn is_hanging_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\t' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{205F}' | '\u{3000}'
    )
}
