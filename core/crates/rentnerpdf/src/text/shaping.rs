//! Itemization and shaping with harfrust.
//!
//! The text is split into segments of one bidi level and script (and at every
//! forced break), so every run is shaped with its own script and direction
//! and the paragraph's language. Within a segment, each grapheme takes a font
//! of the paragraph's fallback chain (`fallback`); consecutive graphemes
//! with the same font form a run, and every run is shaped once with its
//! neighbors as shaping context. A variable font is shaped at the instance
//! font matching chose.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, hash_map::Entry};
use std::hash::BuildHasher;
use std::ops::Range;
use std::str::FromStr;

use harfrust::{Buffer, Direction, Feature, Language, ShapeOptions, ShapePlan, ShaperFont, Tag};

use super::analysis::{Analysis, COMMON, ScriptTag};
use super::fallback::Fallback;
use super::fonts::{Face, FontChain, FontInstance, FontRegistry, FontSnapshot};
use super::model::{Cluster, ClusterFlags, Glyph, Run, ShapedParagraph};
use super::run_cache::{Lookup, RawGlyph, RunCache, RunKey, context_after, context_before};
use super::style::{NumericVariants, ParagraphStyle};
use super::{ShapingMode, StyledTextRun, TextContext};
use crate::error::{Error, ErrorCode};
use crate::ir::{FontSynthesis, OverflowWrap};

/// Bounded shape plans. Beyond the limit, misses are shaped directly.
const MAX_PLANS: usize = 256;

const MAX_INSTANCES: usize = 256;
/// Bound variable instance work retained by one typesetter. Charging the
/// full file per instance is conservative when several share a source.
const MAX_INSTANCE_FONT_BYTES: usize = 16 * 1024 * 1024;

#[derive(PartialEq, Eq, Hash)]
struct PlanKey<F, L> {
    font: F,
    direction: Direction,
    script: ScriptTag,
    language: L,
    /// Optional ligatures are off with letter spacing or intra-word wrapping.
    ligatures: bool,
    numeric: NumericVariants,
}

type OwnedPlanKey = PlanKey<FontInstance, Option<Language>>;
type BorrowedPlanKey<'a> = PlanKey<&'a FontInstance, Option<&'a Language>>;

impl OwnedPlanKey {
    fn borrowed(&self) -> BorrowedPlanKey<'_> {
        PlanKey {
            font: &self.font,
            language: self.language.as_ref(),
            direction: self.direction,
            script: self.script,
            ligatures: self.ligatures,
            numeric: self.numeric,
        }
    }
}

impl BorrowedPlanKey<'_> {
    fn to_owned(&self) -> OwnedPlanKey {
        PlanKey {
            font: self.font.clone(),
            language: self.language.cloned(),
            direction: self.direction,
            script: self.script,
            ligatures: self.ligatures,
            numeric: self.numeric,
        }
    }
}

/// Keep typical text scratch across renders. An unusually large paragraph
/// uses temporary scratch so every thread's resident memory stays bounded.
const MAX_REUSABLE_TEXT_BYTES: usize = 8 * 1024;
const MAX_REUSABLE_LANGUAGE_BYTES: usize = 128;

thread_local! {
    static SHAPER: RefCell<Option<(FontSnapshot, Box<ShapingState>)>> = const { RefCell::new(None) };
}

/// Optional ligature features that can join multiple graphemes.
const OPTIONAL_LIGATURES: [&[u8; 4]; 4] = [b"liga", b"clig", b"dlig", b"hlig"];

/// Variable instances own font data and belong to the render's typesetter.
#[derive(Default)]
pub(super) struct FontInstances {
    instances: HashMap<FontInstance, harfrust::Font>,
    font_bytes: usize,
}

/// Font-independent scratch and plans reused by renders on the same thread.
#[derive(Default)]
struct ShapingState {
    scratch: Scratch,
    analysis: Analysis,
}

pub(super) struct Shaper<'a> {
    state: &'a mut ShapingState,
    fonts: &'a mut FontInstances,
}

#[derive(Default)]
struct Scratch {
    plans: HashMap<u64, (OwnedPlanKey, ShapePlan)>,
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
    vertical: bool,
    ligatures: bool,
    emergency_wrap: bool,
    inline: Option<u32>,
}

impl<'a> RunContext<'a> {
    fn new(
        fonts: &'a FontRegistry,
        runs: &'a RunCache,
        analysis: &'a Analysis,
        text: &'a str,
        style: &'a ParagraphStyle,
        size: f32,
        mode: ShapingMode,
    ) -> Self {
        Self {
            fonts,
            runs,
            analysis,
            text,
            style,
            size,
            language: style
                .language
                .as_deref()
                .and_then(|language| Language::from_str(language).ok()),
            vertical: mode == ShapingMode::Vertical,
            ligatures: mode.optional_ligatures(style),
            emergency_wrap: style.overflow_wrap != OverflowWrap::Normal,
            inline: None,
        }
    }

    fn line_height(&self) -> Option<f32> {
        self.inline
            .map(|_| self.style.line_height.resolve(self.size))
    }
}

impl Shaper<'_> {
    pub(super) fn with<T>(
        fonts: &FontRegistry,
        text_bytes: usize,
        language: Option<&str>,
        instances: &mut FontInstances,
        shape: impl FnOnce(&mut Shaper<'_>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let reusable = text_bytes <= MAX_REUSABLE_TEXT_BYTES
            && language.is_none_or(|tag| tag.len() <= MAX_REUSABLE_LANGUAGE_BYTES);
        let shape_with = |state: &mut ShapingState| {
            shape(&mut Shaper {
                state,
                fonts: instances,
            })
        };
        let Some(snapshot) = fonts.snapshot().filter(|_| reusable) else {
            return shape_with(&mut ShapingState::default());
        };
        SHAPER.with(|slot| {
            let previous = slot.borrow_mut().take();
            let mut state = match previous {
                Some((previous, mut state)) => {
                    if previous != snapshot {
                        state.scratch.plans.clear();
                    }
                    state
                }
                None => Box::new(ShapingState::default()),
            };
            // Release the slot while shaping, and drop partially used scratch
            // if shaping errors or unwinds before it can return to the slot.
            let output = shape_with(&mut state)?;
            if state.scratch.glyphs.capacity() > MAX_REUSABLE_TEXT_BYTES {
                state.scratch.glyphs = Vec::new();
                state.scratch.buffer = Buffer::default();
            }
            *slot.borrow_mut() = Some((snapshot, state));
            Ok(output)
        })
    }

    pub(super) fn analysis(&self) -> &Analysis {
        &self.state.analysis
    }

    pub(super) fn has_cluster_with_multiple_graphemes(&self, paragraph: &ShapedParagraph) -> bool {
        let analysis = self.analysis();
        let mut boundaries = analysis
            .offsets
            .iter()
            .zip(&analysis.grapheme_start)
            .filter_map(|(&offset, &start)| start.then_some(offset))
            .peekable();
        paragraph.clusters.iter().any(|cluster| {
            let text = cluster.text();
            while boundaries.next_if(|&offset| offset <= text.start).is_some() {}
            boundaries.peek().is_some_and(|&offset| offset < text.end)
        })
    }

    /// An interior discretionary break must be between graphemes and the
    /// word must not already have another ICU break inside it.
    pub(super) fn permits_discretionary(
        &self,
        word: Range<usize>,
        split: usize,
        manual: bool,
    ) -> bool {
        let analysis = &self.state.analysis;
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
            && analysis.wraps_before(split)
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
        let context = RunContext::new(
            fonts,
            runs,
            analysis,
            text,
            style,
            run.size,
            ShapingMode::Wrap,
        );
        let mut shaped = ShapedParagraph::default();
        shape_run(
            &context,
            &mut self.state.scratch,
            self.fonts,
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
    pub(super) fn shape(
        &mut self,
        sources: TextContext<'_>,
        text: Cow<'_, str>,
        chain: &FontChain,
        style: &ParagraphStyle,
        mode: ShapingMode,
        inline_runs: &[StyledTextRun<'_>],
    ) -> Result<ShapedParagraph, Error> {
        let TextContext { fonts, runs, .. } = sources;
        let ShapingState { scratch, analysis } = &mut *self.state;
        analysis.analyze(&text, style.direction);
        if mode == ShapingMode::Vertical {
            // Upright text is strong left-to-right for bidi (CSS Writing
            // Modes 4, §5.1): runs are shaped, ordered and painted top to
            // bottom in logical order, right-to-left scripts included.
            analysis.levels.fill(0);
            for paragraph in &mut analysis.paragraphs {
                paragraph.level = 0;
            }
        }
        analysis.apply_word_break(style.word_break);
        analysis.apply_text_wrap(style, inline_runs);
        let primary = chain
            .primary()
            .ok_or_else(|| Error::new(ErrorCode::Internal, "empty font chain"))?;
        // The fallback order of each script, per font chain and language: a
        // paragraph's inline runs can alternate between styles.
        let mut script_chains = fonts.has_fallback_rules().then(HashMap::new);
        let root = RunContext::new(fonts, runs, analysis, &text, style, style.font_size, mode);
        let has_inline = !inline_runs.is_empty();
        let mut inline_index = 0;
        // The context of the inline run at `inline_index`, built once per run.
        let mut span_context: Option<(usize, RunContext<'_>)> = None;
        let mut paragraph = ShapedParagraph {
            paragraphs: analysis.paragraphs.clone(),
            ..ShapedParagraph::default()
        };
        let count = analysis.chars.len();
        // Byte range of the current line of input, the shaping context.
        let mut input_line = 0..line_end(&text, 0);
        let mut start = 0;
        while start < count {
            let inline = if has_inline {
                if analysis.grapheme_start[start] {
                    let byte = analysis.offsets[start];
                    while inline_runs
                        .get(inline_index)
                        .is_some_and(|run| run.end <= byte)
                    {
                        inline_index += 1;
                    }
                }
                inline_runs.get(inline_index)
            } else {
                None
            };
            if let Some(span) = inline
                && span_context
                    .as_ref()
                    .is_none_or(|&(index, _)| index != inline_index)
            {
                let mut context = RunContext::new(
                    fonts,
                    runs,
                    analysis,
                    &text,
                    span.style,
                    span.style.font_size,
                    mode,
                );
                context.emergency_wrap = root.emergency_wrap;
                context.ligatures = mode.inline_ligatures(style, span.style);
                context.inline = Some(span.index);
                span_context = Some((inline_index, context));
            }
            let context = match (inline, &span_context) {
                (Some(_), Some((_, context))) => context,
                _ => &root,
            };
            let active_chain = inline.map_or(chain, |span| span.chain);
            let active_language = inline.map_or(style, |span| span.style).language.as_deref();
            if analysis.chars[start] == '\n' {
                push_hard_break(
                    context,
                    &mut paragraph,
                    start,
                    active_chain.primary().unwrap_or(primary),
                )?;
                start += 1;
                let next = analysis.offsets[start];
                input_line = next..line_end(&text, next);
                continue;
            }
            let level = analysis.levels[start];
            let script = analysis.scripts[start];
            let mut end = start + 1;
            if let Some(span) = inline {
                let inline_end = span.end;
                while end < count
                    && analysis.chars[end] != '\n'
                    && analysis.levels[end] == level
                    && analysis.scripts[end] == script
                    && (analysis.offsets[end] < inline_end || !analysis.grapheme_start[end])
                {
                    end += 1;
                }
            } else {
                while end < count
                    && analysis.chars[end] != '\n'
                    && analysis.levels[end] == level
                    && analysis.scripts[end] == script
                {
                    end += 1;
                }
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
                        .entry((script, std::ptr::from_ref(active_chain), active_language))
                        .or_insert_with(|| {
                            fonts.script_chain(active_chain, script, active_language)
                        })
                        .as_deref()
                })
                .unwrap_or(&active_chain.faces);
            let fallback = Fallback::new(fonts, candidates);
            if let Some(font) = fallback.primary_for_segment(&analysis.chars[start..end]) {
                shape_run(
                    context,
                    scratch,
                    self.fonts,
                    &mut paragraph,
                    font,
                    start..end,
                    &segment,
                )?;
                start = end;
                continue;
            }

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
                        context,
                        scratch,
                        self.fonts,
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
                    context,
                    scratch,
                    self.fonts,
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
        paragraph.text = text.into_owned();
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

pub(super) fn face<'f>(
    fonts: &'f FontRegistry,
    instance: &FontInstance,
) -> Result<&'f Face, Error> {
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
    let flags = ClusterFlags::HARD_BREAK
        .with(ClusterFlags::HANGING, true)
        .with(
            ClusterFlags::BREAK_BEFORE,
            analysis.break_before[index] && analysis.wraps_before(index),
        );
    paragraph.clusters.push(Cluster::new(
        analysis.offsets[index]..analysis.offsets[index + 1],
        glyph..glyph,
        run,
        0.0,
        flags,
    ));
    paragraph.runs.push(Run::new(
        font.id,
        font.variation.clone(),
        FontSynthesis::None,
        context.size,
        context.inline,
        context.line_height(),
        analysis.levels[index],
        COMMON,
        cluster..cluster + 1,
        face.ascent * context.size,
        face.descent * context.size,
    ));
    Ok(())
}

/// Shapes the characters `chars` with one font and appends the run with its
/// clusters in logical order.
fn shape_run(
    context: &RunContext<'_>,
    scratch: &mut Scratch,
    instances: &mut FontInstances,
    paragraph: &mut ShapedParagraph,
    font: &FontInstance,
    chars: Range<usize>,
    segment: &Segment,
) -> Result<(), Error> {
    let (analysis, text) = (context.analysis, context.text);
    let letter_spacing = context.style.letter_spacing;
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
        ligatures: context.ligatures,
        numeric: context.style.numeric,
        text: &text[bytes.clone()],
        pre: context_before(&text[segment.input_line.start..bytes.start]),
        post: context_after(&text[bytes.end..segment.input_line.end]),
    };
    let lookup = context.runs.lookup(&key);
    let glyphs: &[RawGlyph] = match &lookup {
        Lookup::Hit(glyphs) => glyphs,
        Lookup::Miss(hash) => {
            shape_with_harfrust(context, scratch, instances, face, font, &key)?;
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
    // exact capacity on the first run avoids default 4-element over-allocation
    // on short cells and doubling copies.
    if paragraph.glyphs.capacity() == 0 {
        paragraph.glyphs.reserve_exact(count);
    } else {
        paragraph.glyphs.reserve(count);
    }
    if paragraph.clusters.capacity() == 0 {
        paragraph.clusters.reserve_exact(count);
    } else {
        paragraph.clusters.reserve(count);
    }
    if paragraph.runs.capacity() == 0 {
        paragraph.runs.reserve_exact(1);
    }
    let logical = |index: usize| if rtl { count - 1 - index } else { index };
    let per_em = 1.0 / face.units_per_em;
    let run = paragraph.runs.len();
    let first_cluster = paragraph.clusters.len();
    let spaces_hang = context.style.spaces_hang();
    let emergency_wrap = context.emergency_wrap;
    let has_no_wrap = analysis.has_no_wrap();
    let check_expansion_gap =
        !analysis.ascii && matches!(&segment.script, b"Hani" | b"Hira" | b"Kana" | b"Thai");
    let mut char_index = chars.start;
    let mut index = 0;
    if analysis.ascii && !rtl && letter_spacing == 0.0 && !has_no_wrap && !emergency_wrap {
        let text_bytes = text.as_bytes();
        while index < count {
            let cluster_start = glyphs[index].cluster;
            let glyph_start = paragraph.glyphs.len();
            let mut advance = 0.0;
            while index < count && glyphs[index].cluster == cluster_start {
                let raw = glyphs[index];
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
            let start = bytes.start + cluster_start as usize;
            let end = if index < count {
                bytes.start + glyphs[index].cluster as usize
            } else {
                bytes.end
            };
            if start >= end || end > bytes.end || start >= analysis.chars.len() {
                return Err(Error::new(
                    ErrorCode::Internal,
                    format!("shaping returned an invalid cluster {start}..{end}"),
                ));
            }
            let hanging = spaces_hang
                && if end - start == 1 {
                    text_bytes[start] == b' '
                } else {
                    text_bytes[start..end].iter().all(|&byte| byte == b' ')
                };
            let flags = ClusterFlags::default()
                .with(ClusterFlags::BREAK_BEFORE, analysis.break_before[start])
                .with(ClusterFlags::HANGING, hanging);
            paragraph.clusters.push(Cluster::new(
                start..end,
                glyph_start..paragraph.glyphs.len(),
                run,
                advance * context.size,
                flags,
            ));
        }
    } else {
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
            if letter_spacing != 0.0
                && let Some(last) = paragraph.glyphs[glyph_start..].last_mut()
            {
                last.advance += letter_spacing / context.size;
                spacing = letter_spacing;
            }
            let start = bytes.start + cluster_start as usize;
            let end = if index < count {
                bytes.start + glyphs[logical(index)].cluster as usize
            } else {
                bytes.end
            };
            if analysis.ascii {
                char_index = start;
            } else {
                // Clusters are visited in logical order for both directions.
                while char_index < chars.end && analysis.offsets[char_index] < start {
                    char_index += 1;
                }
            }
            if start >= end || end > bytes.end || analysis.offsets.get(char_index) != Some(&start) {
                return Err(Error::new(
                    ErrorCode::Internal,
                    format!("shaping returned an invalid cluster {start}..{end}"),
                ));
            }
            let gap_before = check_expansion_gap
                && paragraph.clusters.last().is_some_and(|previous| {
                    let previous_text = previous.text();
                    previous_text.end == start
                        && !previous.glyphs().is_empty()
                        && analysis.expansion_gap_before(char_index, previous_text.start)
                });
            let hanging = spaces_hang
                && if analysis.ascii {
                    text.as_bytes()[start..end].iter().all(|&byte| byte == b' ')
                } else {
                    text[start..end].chars().all(is_hanging_space)
                };
            let wraps = !has_no_wrap || analysis.wraps_before(char_index);
            let flags = ClusterFlags::default()
                .with(
                    ClusterFlags::BREAK_BEFORE,
                    analysis.break_before[char_index] && wraps,
                )
                .with(ClusterFlags::GAP_BEFORE, gap_before)
                .with(
                    ClusterFlags::EMERGENCY_BEFORE,
                    emergency_wrap
                        && wraps
                        && char_index > 0
                        && !hanging
                        && analysis.grapheme_start[char_index]
                        && analysis.chars[char_index - 1] != '\n',
                )
                .with(ClusterFlags::HANGING, hanging);
            paragraph.clusters.push(Cluster::new(
                start..end,
                glyph_start..paragraph.glyphs.len(),
                run,
                advance * context.size + spacing,
                flags,
            ));
        }
    }
    paragraph.runs.push(Run::new(
        font.id,
        font.variation.clone(),
        face.synthesis(context.style),
        context.size,
        context.inline,
        context.line_height(),
        segment.level,
        segment.script,
        first_cluster..paragraph.clusters.len(),
        face.ascent * context.size,
        face.descent * context.size,
    ));
    Ok(())
}

/// Shapes the run of `key` with harfrust into `scratch.glyphs`, in
/// harfrust's buffer order.
fn shape_with_harfrust(
    context: &RunContext<'_>,
    scratch: &mut Scratch,
    fonts: &mut FontInstances,
    face: &Face,
    font: &FontInstance,
    key: &RunKey<'_>,
) -> Result<(), Error> {
    let Scratch {
        plans,
        buffer,
        glyphs,
    } = scratch;
    let FontInstances {
        instances,
        font_bytes,
    } = fonts;
    let uncached_instance;
    let shaper: &harfrust::Font = if font.variation.is_default() {
        &face.shaper
    } else if instances.len() < MAX_INSTANCES
        && face.data_len() <= MAX_INSTANCE_FONT_BYTES - *font_bytes
    {
        instances.entry(font.clone()).or_insert_with(|| {
            *font_bytes += face.data_len();
            font.variation.instance(&face.shaper)
        })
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
        font,
        direction,
        script: key.script,
        language: context.language.as_ref(),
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
    // Inline runs can carry a language of their own; a long one is not
    // kept, so the reused plans stay bounded.
    let room = plans.len() < MAX_PLANS
        && context
            .language
            .as_ref()
            .is_none_or(|language| language.as_str().len() <= MAX_REUSABLE_LANGUAGE_BYTES);
    let hash = plans.hasher().hash_one(&plan_key);
    let plan = match plans.entry(hash) {
        Entry::Occupied(entry) if entry.get().0.borrowed() == plan_key => &entry.into_mut().1,
        Entry::Vacant(entry) if room => &entry.insert((plan_key.to_owned(), make_plan())).1,
        // A hash collision always uses the same uncached path as a full cache.
        _ => {
            uncached = make_plan();
            &uncached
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
                // (format 12 or 13) can map to larger ones, which the PDF output
                // cannot use: they draw the .notdef glyph instead.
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

/// Spaces that hang at a line end, unless preserved in text that does not
/// wrap: the space (tabs become spaces) and the other breaking space
/// separators. No-break spaces never end a line, so they are not listed.
pub(super) fn is_hanging_space(c: char) -> bool {
    matches!(
        c,
        ' ' | '\u{1680}' | '\u{2000}'..='\u{2006}' | '\u{2008}'..='\u{200A}' | '\u{205F}' | '\u{3000}'
    )
}

#[cfg(test)]
mod tests {
    use super::{MAX_REUSABLE_LANGUAGE_BYTES, SHAPER};
    use crate::cancel::CancelToken;
    use crate::limits::Limits;
    use crate::text::{
        DEFAULT_MAX_RUNS, FontOrigin, FontRegistry, ParagraphStyle, RunBoundary, RunCache,
        StyledTextRun, TextContext, Typesetter,
    };

    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "the bundled font and the inputs are valid"
    )]
    fn threads_keep_no_shape_plan_for_a_long_inline_language() {
        let mut fonts = FontRegistry::default();
        fonts
            .register(
                include_bytes!("../../../../../web/src/fonts/NotoSans-Regular.ttf").to_vec(),
                FontOrigin::User,
            )
            .unwrap();
        // No engine has this id, so the thread's shaping state starts anew.
        fonts.publish_snapshot(u64::MAX, 0);
        let (limits, cancel) = (Limits::default(), CancelToken::new());
        let runs = RunCache::new(DEFAULT_MAX_RUNS);
        let mut typesetter = Typesetter::new(TextContext {
            fonts: &fonts,
            runs: &runs,
            limits: &limits,
            cancel: &cancel,
            hyphenation: None,
        });
        // The paragraph's language is short; the inline run's is not.
        let paragraph = ParagraphStyle::default();
        let span = ParagraphStyle {
            language: Some(format!("x-{}", "a".repeat(MAX_REUSABLE_LANGUAGE_BYTES))),
            ..ParagraphStyle::default()
        };
        let (chain, span_chain) = (fonts.font_chain(&paragraph), fonts.font_chain(&span));
        let boundary = RunBoundary {
            wraps: true,
            depth: 0,
        };
        let text = "short text";
        let inline = [
            StyledTextRun {
                end: 6,
                index: 0,
                style: &paragraph,
                chain: &chain,
                boundary,
            },
            StyledTextRun {
                end: text.len(),
                index: 1,
                style: &span,
                chain: &span_chain,
                boundary,
            },
        ];
        typesetter
            .shape_inline(text, &paragraph, &chain, &inline)
            .unwrap();
        SHAPER.with(|slot| {
            let slot = slot.borrow();
            let (_, state) = slot.as_ref().unwrap();
            let plans = &state.scratch.plans;
            assert!(!plans.is_empty());
            assert!(plans.values().all(|(key, _)| {
                key.language
                    .as_ref()
                    .is_none_or(|language| language.as_str().len() <= MAX_REUSABLE_LANGUAGE_BYTES)
            }));
        });
    }
}
