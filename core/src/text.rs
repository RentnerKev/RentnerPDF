//! Text pipeline (D-04): white space, analysis, font fallback, shaping and
//! line breaking into a RentnerPDF-owned paragraph model.
//!
//! A paragraph passes these stages, each in its own child module:
//!
//! 1. `white_space`: CSS `white-space-collapse` per paragraph or inline run
//!    (`pre-line` by default: collapsible spaces, `\n` as forced break).
//! 2. `analysis`: grapheme clusters and line break opportunities
//!    (`segmentation`), scripts (Unicode property tables) and bidi levels
//!    (`bidi`).
//! 3. `shaping`: itemization into runs of one bidi level, script and font,
//!    with the font of every grapheme from `fallback` (the paragraph's
//!    fallback chain, emoji presentation, missing characters), shaped with
//!    the OpenType shaper at the variable font instance `fonts` matched.
//! 4. `hyphenation`: soft hyphens and language-aware hyphenation points
//!    (CSS `hyphens`).
//! 5. `breaking`, `optimal` and `lines`: greedy, balanced or total-fit
//!    (Knuth–Plass) line breaking in logical order, visual reordering per
//!    line (`bidi`, UAX #9 L2), alignment and justification (`justify`) and
//!    CSS line boxes with half-leading. `truncate` cuts lines with an
//!    ellipsis.
//! 6. `paint`: glyph runs for the PDF writer, in logical order, so text
//!    extraction yields logical text for right-to-left lines too.
//!
//! The public items describe a laid-out [`Paragraph`]; they let callers
//! measure text and inspect line breaks. Like the IR they may change before
//! 1.0.

mod analysis;
mod bidi;
mod breaking;
mod discretionary;
mod fallback;
mod fonts;
mod hyphenation;
mod insets;
mod justify;
mod lines;
mod model;
mod optimal;
mod paint;
mod property;
mod run_cache;
mod segmentation;
mod shaper;
mod shaping;
mod style;
mod truncate;
pub(crate) mod unicode;
mod white_space;

pub use fonts::{FaceInfo, FontFallbackRule, FontId};
pub use model::{Cluster, Glyph, Line, LineFragment, Paragraph, Run};
pub use style::{
    FontStyle, FontVariation, Hyphens, LineHeight, NumericFigures, NumericFractions,
    NumericSpacing, NumericVariants, ParagraphStyle, TextAlign, TextDirection, TextIndent,
    TextWrapMode, TextWrapStyle, WhiteSpaceCollapse,
};

pub(crate) use hyphenation::{
    HyphenationRules, LANGUAGES as HYPHENATION_LANGUAGES, patterns as hyphenation_patterns,
};
pub(crate) use style::MAX_FONT_SIZE;

pub(crate) use bidi::first_strong_direction;
pub(crate) use fonts::{FontChain, FontInstance, FontOrigin, FontRegistry, Variation};
pub(crate) use insets::Inset;
pub(crate) use lines::MeasuredLines;
pub(crate) use model::{LineLayout, ShapedParagraph, ShapedText, SpanEdge};
pub(crate) use paint::ShapedGlyph;
pub(crate) use run_cache::{DEFAULT_MAX_RUNS, RunCache};
#[cfg(any(
    test,
    all(
        not(feature = "line-break-dictionaries"),
        any(rentnerpdf_wasm, rentnerpdf_layout_viewer)
    )
))]
pub(crate) use segmentation::dictionaries;
pub(crate) use truncate::{Ellipsis, Truncation};

use std::borrow::Cow;
use std::sync::Arc;

use crate::cancel::CancelToken;
use crate::error::{Error, ErrorCode};
use crate::ir::{OverflowWrap, WordBreak};
use crate::limits::Limits;
use crate::progress::Progress;
use model::OverflowShape;
use shaping::{FontInstances, Shaper};

/// What every paragraph of a render shares: the engine's fonts and shaped
/// runs, the render's limits, its cancellation token and its progress.
#[derive(Clone, Copy)]
pub(crate) struct TextContext<'a> {
    pub(crate) fonts: &'a FontRegistry,
    pub(crate) runs: &'a RunCache,
    pub(crate) limits: &'a Limits,
    pub(crate) cancel: &'a CancelToken,
    pub(crate) progress: &'a Progress,
    pub(crate) hyphenation: Option<&'a HyphenationRules>,
}

/// A [`TextContext`] that owns its parts, for work on the engine's helper
/// threads. The parts share what is large.
pub(crate) struct OwnedTextContext {
    fonts: FontRegistry,
    runs: RunCache,
    limits: Limits,
    cancel: CancelToken,
    progress: Progress,
    hyphenation: Option<HyphenationRules>,
}

impl TextContext<'_> {
    pub(crate) fn owned(self) -> OwnedTextContext {
        OwnedTextContext {
            fonts: self.fonts.clone(),
            runs: self.runs.clone(),
            limits: *self.limits,
            cancel: self.cancel.clone(),
            progress: self.progress.clone(),
            hyphenation: self.hyphenation.cloned(),
        }
    }
}

impl OwnedTextContext {
    pub(crate) fn context(&self) -> TextContext<'_> {
        TextContext {
            fonts: &self.fonts,
            runs: &self.runs,
            limits: &self.limits,
            cancel: &self.cancel,
            progress: &self.progress,
            hyphenation: self.hyphenation.as_ref(),
        }
    }
}

/// Lays out paragraphs with the fonts and limits of one render.
pub(crate) struct Typesetter<'a> {
    context: TextContext<'a>,
    font_instances: FontInstances,
}

/// One range of a paragraph with its shaping style and the originating inline run.
/// Ranges start where their predecessor ends.
#[derive(Clone, Copy)]
pub(crate) struct StyledTextRun<'a> {
    pub(crate) end: usize,
    pub(crate) index: u32,
    pub(crate) style: &'a ParagraphStyle,
    pub(crate) chain: &'a FontChain,
    /// Where the run meets its predecessor.
    pub(crate) boundary: RunBoundary,
}

/// The nearest common ancestor of an inline run and its predecessor, whose
/// `text-wrap-mode` decides whether a soft wrap may occur between them
/// (CSS Text 3, §5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RunBoundary {
    /// Whether the ancestor's text may wrap.
    pub(crate) wraps: bool,
    /// The ancestor's depth below the paragraph, which is 0.
    pub(crate) depth: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShapingMode {
    Wrap,
    Emergency,
    Unwrapped,
    Vertical,
}

impl ShapingMode {
    fn optional_ligatures(self, style: &ParagraphStyle) -> bool {
        self.inline_ligatures(style, style)
    }

    /// Whether an inline run of a paragraph keeps optional ligatures: its
    /// own letter spacing turns them off, and so does the paragraph's
    /// `word-break: break-all`, which decides the breaks within words.
    fn inline_ligatures(self, paragraph: &ParagraphStyle, run: &ParagraphStyle) -> bool {
        run.letter_spacing == 0.0
            && self != Self::Emergency
            && (self != Self::Wrap || paragraph.word_break != WordBreak::BreakAll)
    }
}

impl<'a> Typesetter<'a> {
    pub(crate) fn new(context: TextContext<'a>) -> Self {
        Self {
            context,
            font_instances: FontInstances::default(),
        }
    }

    /// `Err(ABORTED)` once the render is cancelled; for loops that do not
    /// shape on every step, such as one per page.
    pub(crate) fn check_cancel(&self) -> Result<(), Error> {
        self.context.cancel.check()
    }

    pub(crate) fn fonts(&self) -> &'a FontRegistry {
        self.context.fonts
    }

    /// Shapes `text` and breaks it into lines of at most `style.max_width`.
    pub(crate) fn paragraph(
        &mut self,
        text: &str,
        style: &ParagraphStyle,
    ) -> Result<Paragraph, Error> {
        let shaped = self.shape_with(
            text,
            |text| white_space::collapse(text, style.white_space_collapse),
            style,
            None,
            if style.max_width.is_finite() {
                ShapingMode::Wrap
            } else {
                ShapingMode::Unwrapped
            },
        )?;
        let layout = shaped.lines(style);
        Ok(Paragraph::new(shaped.paragraph, layout))
    }

    /// Shapes `text` once; [`ShapedText::lines`] breaks it at any width.
    /// `style.max_width` does not matter here.
    pub(crate) fn shape(
        &mut self,
        text: &str,
        style: &ParagraphStyle,
        chain: Option<&FontChain>,
    ) -> Result<ShapedText, Error> {
        self.shape_with(
            text,
            |text| white_space::collapse(text, style.white_space_collapse),
            style,
            chain,
            ShapingMode::Wrap,
        )
    }

    pub(crate) fn shape_inline(
        &mut self,
        text: &str,
        style: &ParagraphStyle,
        chain: &FontChain,
        runs: &[StyledTextRun<'_>],
    ) -> Result<ShapedText, Error> {
        self.context.cancel.check()?;
        check_text_bytes(text.len(), self.context.limits.max_text_bytes)?;
        if style.font_size != 0.0 {
            style.validate()?;
        }
        for run in runs {
            run.style.validate()?;
        }
        let (text, runs) = white_space::collapse_runs(text, style.white_space_collapse, runs);
        check_expanded_text_bytes(text.len(), self.context.limits.max_text_bytes)?;
        self.shape_processed(text, style, Some(chain), ShapingMode::Wrap, &runs)
    }

    /// Shapes `text` like [`Self::shape_inline`]. `notes` are the places of
    /// its notes: ascending byte offsets.
    pub(crate) fn shape_with_notes(
        &mut self,
        text: &str,
        style: &ParagraphStyle,
        chain: &FontChain,
        runs: &[StyledTextRun<'_>],
        notes: Box<[usize]>,
    ) -> Result<ShapedText, Error> {
        let mut shaped = self.shape_inline(text, style, chain, runs)?;
        let root = style.white_space_collapse;
        shaped.notes = Some(white_space::collapsed_places(text, root, runs, notes));
        Ok(shaped)
    }

    /// Shapes `text` as it is, without white space processing, and lays it
    /// out as one line with its spaces (SVG text, whose white space the SVG
    /// rules already processed). Line breaks in `text` become spaces.
    pub(crate) fn shape_line(
        &mut self,
        text: &str,
        style: &ParagraphStyle,
    ) -> Result<(ShapedText, Line), Error> {
        self.shape_unbroken(text, style, ShapingMode::Unwrapped)
    }

    /// Shapes an upright vertical SVG text chunk with the font's vertical metrics.
    pub(crate) fn shape_vertical_line(
        &mut self,
        text: &str,
        style: &ParagraphStyle,
    ) -> Result<(ShapedText, Line), Error> {
        self.shape_unbroken(text, style, ShapingMode::Vertical)
    }

    /// The ellipsis that cuts text in `style`: `…`, or three periods in
    /// fonts without it.
    pub(crate) fn ellipsis(
        &mut self,
        rules: Truncation,
        style: &ParagraphStyle,
        chain: &FontChain,
    ) -> Result<Ellipsis, Error> {
        let mut shape = |text: &str| {
            let mode = ShapingMode::Unwrapped;
            self.shape_with(text, |text| Cow::Borrowed(text), style, Some(chain), mode)
                .map(|shaped| shaped.paragraph)
        };
        // A zero font size draws nothing, as in CSS.
        let mut shaped = ShapedParagraph::default();
        if style.font_size > 0.0 {
            shaped = shape("…")?;
            if !shaped.missing.is_empty() {
                let periods = shape("...")?;
                if periods.missing.is_empty() {
                    shaped = periods;
                }
            }
        }
        Ok(Ellipsis::new(rules, shaped))
    }

    fn shape_unbroken(
        &mut self,
        text: &str,
        style: &ParagraphStyle,
        mode: ShapingMode,
    ) -> Result<(ShapedText, Line), Error> {
        let shaped = self.shape_with(
            text,
            |text| {
                if text.contains(['\n', '\r']) {
                    Cow::Owned(text.replace(['\n', '\r'], " "))
                } else {
                    Cow::Borrowed(text)
                }
            },
            style,
            None,
            mode,
        )?;
        let line = lines::unbroken(&shaped, style);
        Ok((shaped, line))
    }

    /// Shapes `text` after `white_space` processed it.
    fn shape_with(
        &mut self,
        text: &str,
        white_space: impl FnOnce(&str) -> Cow<'_, str>,
        style: &ParagraphStyle,
        chain: Option<&FontChain>,
        mode: ShapingMode,
    ) -> Result<ShapedText, Error> {
        // Paragraph granularity of cancellation (concurrency model).
        self.context.cancel.check()?;
        check_text_bytes(text.len(), self.context.limits.max_text_bytes)?;
        style.validate()?;
        let text = white_space(text);
        check_expanded_text_bytes(text.len(), self.context.limits.max_text_bytes)?;
        self.shape_processed(text, style, chain, mode, &[])
    }

    fn shape_processed(
        &mut self,
        text: Cow<'_, str>,
        style: &ParagraphStyle,
        chain: Option<&FontChain>,
        mode: ShapingMode,
        runs: &[StyledTextRun<'_>],
    ) -> Result<ShapedText, Error> {
        let fonts = self.context.fonts;
        let cached;
        let chain = if let Some(chain) = chain {
            chain
        } else {
            cached = fonts.font_chain(style);
            &cached
        };
        let Some(primary) = chain.primary() else {
            if text.is_empty() {
                return Ok(ShapedText::default());
            }
            return Err(Error::new(
                ErrorCode::FontNotFound,
                "no font is registered; pass font files to the engine",
            ));
        };
        let vertical = mode == ShapingMode::Vertical;
        let context = self.context;
        let (paragraph, discretionary, overflow) = Shaper::with(
            fonts,
            text.len(),
            style.language.as_deref(),
            &mut self.font_instances,
            |shaper| {
                let mut paragraph = shaper.shape(context, text, chain, style, mode, runs)?;
                let discretionary = if vertical {
                    None
                } else {
                    let points = hyphenation::prepare(
                        &mut paragraph,
                        fonts,
                        style,
                        runs,
                        shaper.analysis(),
                        context.hyphenation,
                    );
                    if mode == ShapingMode::Wrap {
                        discretionary::prepare(
                            context,
                            &mut paragraph,
                            shaper,
                            style,
                            points,
                            runs,
                        )?
                    } else {
                        None
                    }
                };
                let overflow = if mode == ShapingMode::Wrap
                    && style.overflow_wrap != OverflowWrap::Normal
                    && (mode.optional_ligatures(style)
                        || runs
                            .iter()
                            .any(|run| mode.inline_ligatures(style, run.style)))
                    && shaper.has_cluster_with_multiple_graphemes(&paragraph)
                {
                    context.cancel.check()?;
                    let mut alternative = shaper.shape(
                        context,
                        Cow::Borrowed(&paragraph.text),
                        chain,
                        style,
                        ShapingMode::Emergency,
                        runs,
                    )?;
                    hyphenation::prepare(
                        &mut alternative,
                        fonts,
                        style,
                        runs,
                        shaper.analysis(),
                        context.hyphenation,
                    );
                    OverflowShape::new(&paragraph, alternative)
                } else {
                    None
                };
                Ok((paragraph, discretionary, overflow))
            },
        )?;
        let face = shaping::face(fonts, primary)?;
        Ok(ShapedText {
            paragraph,
            discretionary,
            overflow,
            strut_ascent: face.ascent,
            strut_descent: face.descent,
            single_line_hint: 0,
            ellipsis: None,
            marker_below: None,
            notes: None,
            edges: None,
        })
    }
}

impl ShapedText {
    /// The lines at `style.max_width`, aligned by `style.text_align`.
    pub(crate) fn lines(&self, style: &ParagraphStyle) -> LineLayout {
        lines::lay_out(self, style, style.max_width, None)
    }

    /// The lines at `max_width` instead of `style.max_width`.
    pub(crate) fn lines_at(
        &self,
        style: &ParagraphStyle,
        max_width: f32,
        measured: Option<MeasuredLines>,
    ) -> LineLayout {
        lines::lay_out(self, style, max_width, measured)
    }

    /// Single-line fast path when `max_content` already fits in `max_width`.
    pub(crate) fn single_line_at(
        &self,
        style: &ParagraphStyle,
        max_width: f32,
        max_content: f32,
    ) -> Option<LineLayout> {
        lines::single_line_layout(self, style, max_width, max_content)
    }

    /// Min-content width, max-content width and max-content height.
    pub(crate) fn intrinsic_sizes(&mut self, style: &ParagraphStyle) -> (f32, f32, f32) {
        lines::intrinsic_sizes(self, style)
    }

    /// The baseline of a line without any text.
    pub(crate) fn empty_baseline(&self, style: &ParagraphStyle) -> f32 {
        lines::empty_baseline(self, style)
    }

    /// Cuts lines as `ellipsis` says.
    pub(crate) fn set_ellipsis(&mut self, ellipsis: Arc<Ellipsis>) {
        // Its word parts stand for several clusters. A cut needs them all.
        self.discretionary = None;
        self.ellipsis = Some(ellipsis);
    }

    /// Height and line ranges at `max_width`, reusable by `lines_at`.
    pub(crate) fn measure_lines(&self, style: &ParagraphStyle, max_width: f32) -> MeasuredLines {
        lines::measure_lines(self, style, max_width)
    }
}

pub(crate) fn check_text_bytes(bytes: usize, limit: usize) -> Result<(), Error> {
    if bytes > limit {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("the text has {bytes} bytes, the limit is {limit}"),
        ));
    }
    Ok(())
}

/// The limit again after white space processing: a preserved tab becomes
/// up to eight spaces, and shaping memory grows with the processed text.
/// Nothing else lengthens the text, so only tabs can exceed the limit here.
fn check_expanded_text_bytes(bytes: usize, limit: usize) -> Result<(), Error> {
    if bytes > limit {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("the text has {bytes} bytes once its tabs are expanded, the limit is {limit}"),
        ));
    }
    Ok(())
}
