//! Itemization and shaping with harfrust.
//!
//! The text is split into segments of one bidi level and script (and at every
//! forced break), so every run is shaped with its own script and direction
//! and the paragraph's language. Within a segment, each grapheme takes a font
//! of the paragraph's fallback chain (`fallback`); consecutive graphemes
//! with the same font form a run, and every run is shaped once with its
//! neighbors as shaping context. A variable font is shaped at the instance
//! font matching chose.

use std::collections::HashMap;
use std::ops::Range;
use std::str::FromStr;

use harfrust::{Buffer, Direction, Feature, Language, ShapeOptions, ShapePlan, ShaperFont, Tag};

use super::analysis::{Analysis, COMMON, ScriptTag};
use super::fallback::Fallback;
use super::fonts::{Face, FontChain, FontInstance, FontRegistry};
use super::model::{Cluster, Glyph, Run, ShapedParagraph};
use super::run_cache::{Lookup, RawGlyph, RunCache, RunKey, context_after, context_before};
use super::style::{NumericVariants, ParagraphStyle};
use crate::error::{Error, ErrorCode};
use crate::ir::FontSynthesis;

/// Shape plans kept per render. A document with many languages could create
/// many plans; beyond this bound plans are built per run instead of cached.
const MAX_PLANS: usize = 256;

/// Variable font instances kept per render, like shape plans.
const MAX_INSTANCES: usize = 256;

#[derive(PartialEq, Eq, Hash)]
struct PlanKey {
    font: FontInstance,
    direction: Direction,
    script: ScriptTag,
    language: Option<Language>,
    /// Optional ligatures are off with letter spacing (CSS Text 3, §8.2).
    ligatures: bool,
    numeric: NumericVariants,
}

/// Optional ligature features, turned off when letters are spaced.
const OPTIONAL_LIGATURES: [&[u8; 4]; 4] = [b"liga", b"clig", b"dlig", b"hlig"];

/// Shaping state reused across the paragraphs of one render.
#[derive(Default)]
pub(crate) struct Shaper {
    scratch: Scratch,
    analysis: Analysis,
}

/// The shape plan cache, harfrust's buffer and the glyphs of the last run.
#[derive(Default)]
struct Scratch {
    plans: HashMap<PlanKey, ShapePlan>,
    /// harfrust's view of variable font instances; the default instance is
    /// the face's own font.
    instances: HashMap<FontInstance, harfrust::Font>,
    buffer: Buffer,
    glyphs: Vec<RawGlyph>,
}

/// What every run of one paragraph shares.
struct RunContext<'a> {
    fonts: &'a FontRegistry,
    runs: &'a RunCache,
    analysis: &'a Analysis,
    text: &'a str,
    style: &'a ParagraphStyle,
    size: f32,
    language: Option<Language>,
    letter_spacing: f32,
    numeric: NumericVariants,
    vertical: bool,
}

impl Shaper {
    pub(super) fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    /// An interior discretionary break must be between graphemes and the
    /// word must not already have another ICU break inside it.
    pub(super) fn permits_discretionary(
        &self,
        word: Range<usize>,
        split: usize,
        manual: bool,
    ) -> bool {
        let analysis = &self.analysis;
        let Some(first) = analysis.char_at(word.start) else {
            return false;
        };
        let Some(split) = analysis.char_at(split) else {
            return false;
        };
        let end = analysis
            .offsets
            .partition_point(|&offset| offset < word.end);
        analysis.grapheme_start[split]
            && analysis.break_before[split] == manual
            && analysis.break_before[first + 1..end]
                .iter()
                .enumerate()
                .all(|(index, &point)| !point || first + 1 + index == split)
    }

    /// Shapes a piece in the original run's font, script and direction.
    pub(super) fn discretionary_run(
        &mut self,
        fonts: &FontRegistry,
        runs: &RunCache,
        analysis: &mut Analysis,
        text: &str,
        style: &ParagraphStyle,
        run: &Run,
    ) -> Result<ShapedParagraph, Error> {
        analysis.analyze(text, style.direction);
        let context = RunContext {
            fonts,
            runs,
            analysis,
            text,
            style,
            size: run.size,
            language: style
                .language
                .as_deref()
                .and_then(|language| Language::from_str(language).ok()),
            letter_spacing: style.letter_spacing,
            numeric: style.numeric,
            vertical: false,
        };
        let mut shaped = ShapedParagraph::default();
        shape_run(
            &context,
            &mut self.scratch,
            &mut shaped,
            &run.instance(),
            0..analysis.chars.len(),
            &Segment {
                level: run.level,
                script: run.script,
                input_line: 0..text.len(),
            },
        )?;
        Ok(shaped)
    }

    /// Shapes `text` (already white-space processed) with the fallback
    /// chain; `chain` must not be empty.
    pub(crate) fn shape(
        &mut self,
        fonts: &FontRegistry,
        runs: &RunCache,
        text: String,
        chain: &FontChain,
        style: &ParagraphStyle,
        vertical: bool,
    ) -> Result<ShapedParagraph, Error> {
        let Self { scratch, analysis } = self;
        analysis.analyze(&text, style.direction);
        let primary = chain
            .primary()
            .ok_or_else(|| Error::new(ErrorCode::Internal, "empty font chain"))?;
        // A paragraph has one language. Reuse its candidate order for every
        // bidi segment of a script, including segments on later lines.
        let mut script_chains = fonts.has_fallback_rules().then(HashMap::new);
        let context = RunContext {
            fonts,
            runs,
            analysis,
            text: &text,
            style,
            size: style.font_size,
            language: style
                .language
                .as_deref()
                .and_then(|language| Language::from_str(language).ok()),
            letter_spacing: style.letter_spacing,
            numeric: style.numeric,
            vertical,
        };
        let mut paragraph = ShapedParagraph {
            paragraphs: analysis.paragraphs.clone(),
            ..ShapedParagraph::default()
        };
        let count = analysis.chars.len();
        // Byte range of the current line of input, the shaping context.
        let mut input_line = 0..line_end(&text, 0);
        let mut start = 0;
        while start < count {
            if analysis.chars[start] == '\n' {
                push_hard_break(&context, &mut paragraph, start, primary)?;
                start += 1;
                let next = analysis.offsets[start];
                input_line = next..line_end(&text, next);
                continue;
            }
            let level = analysis.levels[start];
            let script = analysis.scripts[start];
            let mut end = start + 1;
            while end < count
                && analysis.chars[end] != '\n'
                && analysis.levels[end] == level
                && analysis.scripts[end] == script
            {
                end += 1;
            }
            let segment = Segment {
                level,
                script,
                input_line: input_line.clone(),
            };
            let candidates = script_chains
                .as_mut()
                .and_then(|chains| {
                    chains
                        .entry(script)
                        .or_insert_with(|| {
                            fonts.script_chain(chain, script, style.language.as_deref())
                        })
                        .as_deref()
                })
                .unwrap_or(&chain.faces);
            let fallback = Fallback::new(fonts, candidates);
            let mut run_start = start;
            let mut run_font: Option<usize> = None;
            let mut grapheme = start;
            while grapheme < end {
                let mut grapheme_end = grapheme + 1;
                while grapheme_end < end && !analysis.grapheme_start[grapheme_end] {
                    grapheme_end += 1;
                }
                let font = fallback.select(
                    &analysis.chars[grapheme..grapheme_end],
                    run_font,
                    &mut paragraph.missing,
                );
                if let Some(current) = run_font
                    && current != font
                {
                    let run = run_start..grapheme;
                    shape_run(
                        &context,
                        scratch,
                        &mut paragraph,
                        &candidates[current],
                        run,
                        &segment,
                    )?;
                    run_start = grapheme;
                }
                run_font = Some(font);
                grapheme = grapheme_end;
            }
            if let Some(font) = run_font {
                let run = run_start..end;
                shape_run(
                    &context,
                    scratch,
                    &mut paragraph,
                    &candidates[font],
                    run,
                    &segment,
                )?;
            }
            start = end;
        }
        paragraph.missing.sort_unstable();
        paragraph.missing.dedup();
        paragraph.text = text;
        Ok(paragraph)
    }
}

/// Bidi level, script and shaping context of consecutive runs.
struct Segment {
    level: u8,
    script: ScriptTag,
    input_line: Range<usize>,
}

fn line_end(text: &str, from: usize) -> usize {
    text[from..]
        .find('\n')
        .map_or(text.len(), |index| from + index)
}

fn face<'f>(fonts: &'f FontRegistry, instance: &FontInstance) -> Result<&'f Face, Error> {
    fonts
        .face(instance.id)
        .ok_or_else(|| Error::new(ErrorCode::Internal, "selected font is missing"))
}

/// A forced break becomes a cluster without glyphs in a run of its own, so the
/// clusters keep tiling the text.
fn push_hard_break(
    context: &RunContext<'_>,
    paragraph: &mut ShapedParagraph,
    index: usize,
    font: &FontInstance,
) -> Result<(), Error> {
    let face = face(context.fonts, font)?;
    let analysis = context.analysis;
    let run = paragraph.runs.len();
    let cluster = paragraph.clusters.len();
    let glyph = paragraph.glyphs.len();
    paragraph.clusters.push(Cluster {
        text: analysis.offsets[index]..analysis.offsets[index + 1],
        glyphs: glyph..glyph,
        advance: 0.0,
        run,
        break_before: analysis.break_before[index],
        gap_before: false,
        hard_break: true,
        hanging: true,
        hyphen: false,
    });
    paragraph.runs.push(Run {
        font: font.id,
        variation: font.variation.clone(),
        synthesis: FontSynthesis::None,
        size: context.size,
        level: analysis.levels[index],
        script: COMMON,
        clusters: cluster..cluster + 1,
        ascent: face.ascent * context.size,
        descent: face.descent * context.size,
    });
    Ok(())
}

/// Shapes the characters `chars` with one font and appends the run with its
/// clusters in logical order.
fn shape_run(
    context: &RunContext<'_>,
    scratch: &mut Scratch,
    paragraph: &mut ShapedParagraph,
    font: &FontInstance,
    chars: Range<usize>,
    segment: &Segment,
) -> Result<(), Error> {
    let (analysis, text) = (context.analysis, context.text);
    let face = face(context.fonts, font)?;
    let bytes = analysis.offsets[chars.start]..analysis.offsets[chars.end];
    let rtl = !context.vertical && segment.level % 2 == 1;
    // harfrust keeps five characters of context on each side; the key holds
    // the same, so a cached run is exactly what shaping would return.
    let key = RunKey {
        font: font.id,
        variation: &font.variation,
        rtl,
        vertical: context.vertical,
        script: segment.script,
        language: context.language.as_ref(),
        ligatures: context.letter_spacing == 0.0,
        numeric: context.numeric,
        text: &text[bytes.clone()],
        pre: context_before(&text[segment.input_line.start..bytes.start]),
        post: context_after(&text[bytes.end..segment.input_line.end]),
    };
    let lookup = context.runs.lookup(&key);
    let glyphs: &[RawGlyph] = match &lookup {
        Lookup::Hit(glyphs) => glyphs,
        Lookup::Miss(hash) => {
            shape_with_harfrust(context, scratch, face, font, &key)?;
            if let Some(hash) = *hash {
                context.runs.insert(hash, &key, &scratch.glyphs);
            }
            &scratch.glyphs
        }
    };

    // harfrust returns right-to-left glyphs in visual order; walk them in
    // logical order and group them by cluster (a byte offset in the run).
    let count = glyphs.len();
    // Most paragraphs are a single run (table cells, labels): reserving
    // what this run adds keeps their vectors at their final size instead of
    // growing them by doubling. A run has at most one cluster per glyph.
    paragraph.glyphs.reserve(count);
    paragraph.clusters.reserve(count);
    if paragraph.runs.capacity() == 0 {
        paragraph.runs.reserve_exact(1);
    }
    let logical = |index: usize| if rtl { count - 1 - index } else { index };
    let per_em = 1.0 / face.units_per_em;
    let run = paragraph.runs.len();
    let first_cluster = paragraph.clusters.len();
    let mut index = 0;
    while index < count {
        let cluster_start = glyphs[logical(index)].cluster;
        let glyph_start = paragraph.glyphs.len();
        let mut advance = 0.0;
        while index < count && glyphs[logical(index)].cluster == cluster_start {
            let raw = glyphs[logical(index)];
            let glyph = Glyph {
                id: raw.id,
                advance: raw.advance as f32 * per_em,
                x_offset: raw.x_offset as f32 * per_em,
                y_offset: raw.y_offset as f32 * per_em,
            };
            advance += glyph.advance;
            paragraph.glyphs.push(glyph);
            index += 1;
        }
        if rtl {
            // Keep a cluster's glyphs in paint order.
            paragraph.glyphs[glyph_start..].reverse();
        }
        // Letter spacing widens every cluster that draws glyphs.
        let mut spacing = 0.0;
        if context.letter_spacing != 0.0
            && let Some(last) = paragraph.glyphs[glyph_start..].last_mut()
        {
            last.advance += context.letter_spacing / context.size;
            spacing = context.letter_spacing;
        }
        let start = bytes.start + cluster_start as usize;
        let end = if index < count {
            bytes.start + glyphs[logical(index)].cluster as usize
        } else {
            bytes.end
        };
        let first_char = analysis
            .char_at(start)
            .filter(|_| start < end && end <= bytes.end)
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::Internal,
                    format!("shaping returned an invalid cluster {start}..{end}"),
                )
            })?;
        let gap_before = paragraph.clusters.last().is_some_and(|previous| {
            previous.text.end == start
                && !previous.glyphs.is_empty()
                && analysis.expansion_gap_before(first_char, previous.text.start)
        });
        paragraph.clusters.push(Cluster {
            text: start..end,
            glyphs: glyph_start..paragraph.glyphs.len(),
            advance: advance * context.size + spacing,
            run,
            break_before: analysis.break_before[first_char],
            gap_before,
            hard_break: false,
            hanging: text[start..end].chars().all(is_hanging_space),
            hyphen: false,
        });
    }
    paragraph.runs.push(Run {
        font: font.id,
        variation: font.variation.clone(),
        synthesis: face.synthesis(context.style),
        size: context.size,
        level: segment.level,
        script: segment.script,
        clusters: first_cluster..paragraph.clusters.len(),
        ascent: face.ascent * context.size,
        descent: face.descent * context.size,
    });
    Ok(())
}

/// Shapes the run of `key` with harfrust into `scratch.glyphs`, in
/// harfrust's buffer order.
fn shape_with_harfrust(
    context: &RunContext<'_>,
    scratch: &mut Scratch,
    face: &Face,
    font: &FontInstance,
    key: &RunKey<'_>,
) -> Result<(), Error> {
    let Scratch {
        plans,
        instances,
        buffer,
        glyphs,
    } = scratch;
    let uncached_instance;
    let shaper: &harfrust::Font = if font.variation.is_default() {
        &face.shaper
    } else if instances.len() < MAX_INSTANCES {
        instances
            .entry(font.clone())
            .or_insert_with(|| font.variation.instance(&face.shaper))
    } else {
        match instances.get(font) {
            Some(instance) => instance,
            None => {
                uncached_instance = font.variation.instance(&face.shaper);
                &uncached_instance
            }
        }
    };
    let direction = if key.vertical {
        Direction::TopToBottom
    } else if key.rtl {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    };
    let script = harfrust::Script::from_iso15924_tag(Tag::new(&key.script));
    let plan_key = PlanKey {
        font: font.clone(),
        direction,
        script: key.script,
        language: context.language.clone(),
        ligatures: key.ligatures,
        numeric: key.numeric,
    };
    let make_plan = || {
        let mut features: Vec<Feature> = key
            .numeric
            .features()
            .map(|tag| Feature::new(Tag::new(tag), 1, ..))
            .collect();
        if !key.ligatures {
            features.extend(OPTIONAL_LIGATURES.map(|tag| Feature::new(Tag::new(tag), 0, ..)));
        }
        ShapePlan::new(
            shaper,
            direction,
            script,
            context.language.as_ref(),
            &features,
        )
    };
    let uncached;
    let plan = if plans.len() < MAX_PLANS {
        plans.entry(plan_key).or_insert_with(make_plan)
    } else {
        match plans.get(&plan_key) {
            Some(plan) => plan,
            None => {
                uncached = make_plan();
                &uncached
            }
        }
    };

    buffer.clear();
    buffer.push_str(key.text);
    buffer.set_pre_context(key.pre);
    buffer.set_post_context(key.post);
    buffer.set_direction(direction);
    buffer.set_script(script);
    buffer.set_language(context.language.clone());
    harfrust::shape(
        &ShaperFont::new(shaper),
        buffer,
        ShapeOptions::new().plan(Some(plan)),
    )
    .map_err(|error| Error::new(ErrorCode::Internal, format!("shaping failed: {error:?}")))?;
    glyphs.clear();
    glyphs.extend(
        buffer
            .glyph_infos()
            .iter()
            .zip(buffer.glyph_positions())
            .map(|(info, position)| RawGlyph {
                // OpenType glyph ids are 16-bit, but a malformed cmap
                // (format 12 or 13) can map to larger ones, which krilla
                // panics on: they draw the .notdef glyph instead.
                id: if info.glyph_id > u32::from(u16::MAX) {
                    0
                } else {
                    info.glyph_id
                },
                cluster: info.cluster,
                advance: if key.vertical {
                    position.y_advance.saturating_neg()
                } else {
                    position.x_advance
                },
                x_offset: position.x_offset,
                y_offset: position.y_offset,
            }),
    );
    Ok(())
}

/// Spaces that hang at a line end under `white-space: normal`/`pre-line`:
/// the space (tabs are collapsed into it) and the other breaking space
/// separators. No-break spaces never end a line, so they are not listed.
fn is_hanging_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\u{1680}' | '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200A}' | '\u{205F}' | '\u{3000}'
    )
}
