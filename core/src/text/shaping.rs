//! Itemization and first-party OpenType shaping.
//!
//! The text is split into segments of one bidi level and script (and at every
//! forced break), so every run is shaped with its own script and direction
//! and the paragraph's language. Within a segment, each grapheme takes a font
//! of the paragraph's fallback chain (`fallback`); consecutive graphemes
//! with the same font form a run, and every run is shaped once with its
//! neighbors as shaping context. A variable font is shaped at the instance
//! font matching chose.

mod run;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::str::FromStr;

use crate::fonts::sfnt::Location;

use super::shaper::{Direction, Language, ShapePlan, ShaperScratch};

use super::analysis::{Analysis, ScriptTag};
use super::fallback::Fallback;
use super::fonts::{Face, FontChain, FontInstance, FontRegistry, FontSnapshot};
use super::hyphenation::SOFT_HYPHEN;
use super::model::{Run, ShapedParagraph, SmallOne};
use super::run_cache::{RawGlyph, RunCache};
use super::style::{NumericVariants, ParagraphStyle};
use super::{ShapingMode, StyledTextRun, TextContext};
use crate::error::{Error, ErrorCode};
use crate::ir::OverflowWrap;
use run::{push_hard_break, shape_run};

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

/// Variable instances own font data and belong to the render's typesetter.
#[derive(Default)]
pub(super) struct FontInstances {
    instances: HashMap<FontInstance, Location>,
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
    plans: crate::hash::FxHashMap<u64, (OwnedPlanKey, ShapePlan)>,
    glyphs: Vec<RawGlyph>,
    shaper: ShaperScratch,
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
            }
            state
                .scratch
                .shaper
                .shrink_if_oversized(MAX_REUSABLE_TEXT_BYTES);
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
        #[cfg(not(feature = "line-break-dictionaries"))]
        super::segmentation::dictionaries::check()?;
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
            paragraphs: SmallOne::from_slice(&analysis.paragraphs),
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
                let chars = &analysis.chars[grapheme..grapheme_end];
                // In right-to-left text, the letters around a soft hyphen can
                // join, so it stays in their run.
                let font = if chars == [SOFT_HYPHEN] && level.is_multiple_of(2) {
                    fallback.select_hyphen(run_font)
                } else {
                    fallback.select(chars, run_font, &mut paragraph.missing)
                };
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
mod tests;
