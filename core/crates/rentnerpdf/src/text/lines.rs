//! Line assembly: visual order per line (UAX #9 L2), alignment, justification
//! and line boxes.
//!
//! Line boxes follow CSS 2.1 §10.8.1: every font on a line gets half-leading
//! `(line-height − (ascent + descent)) / 2` above and below, and the line box
//! encloses those boxes and the strut (the primary font of the paragraph). With
//! one font, every line is exactly `line-height` tall.

use std::cell::RefCell;
use std::ops::Range;

use super::bidi::{reorder_visual, visual_order};
use super::breaking::{Measure, TOLERANCE, break_balanced, break_lines, greedy_lines};
use super::justify::Spacing;
use super::model::{Line, LineFragment, LineLayout, Run, ShapedParagraph, ShapedText};
use super::optimal;
use super::style::{ParagraphStyle, TextAlign, TextWrapStyle};

/// Size queries need just line boundaries and height. The final layout at
/// this exact width uses those boundaries to materialize the fragments.
pub(crate) struct MeasuredLines {
    width: f32,
    pub(crate) height: f32,
    ranges: Vec<Range<usize>>,
}

impl MeasuredLines {
    pub(crate) fn matches_width(&self, width: f32) -> bool {
        self.width.to_bits() == width.to_bits()
    }
}

/// Breaks `text` into lines of at most `max_width` and aligns them. Only
/// `font_size`, `line_height`, `text_align` and `text_wrap_style` of `style`
/// matter here; the rest went into shaping.
pub(crate) fn lay_out(
    text: &ShapedText,
    style: &ParagraphStyle,
    max_width: f32,
    measured: Option<MeasuredLines>,
) -> LineLayout {
    let discretionary = text
        .discretionary
        .as_deref()
        .filter(|_| max_width.is_finite());
    let measure = Measure::with_discretionary(&text.paragraph, discretionary);
    let line_height = style.line_height.resolve(style.font_size);
    let strut = strut_box(text, style, line_height);
    let justify = style.text_align == TextAlign::Justify && max_width.is_finite();
    let mut ranges = measured
        .filter(|measured| measured.matches_width(max_width))
        .map_or_else(
            || {
                line_ranges(
                    &text.paragraph,
                    style.text_wrap_style,
                    &measure,
                    max_width,
                    justify,
                )
            },
            |measured| measured.ranges,
        );
    let paragraph = measure
        .discretionary
        .and_then(|words| words.materialize(&text.paragraph, &mut ranges));
    let shaped = paragraph.as_deref().unwrap_or(&text.paragraph);
    let actual_measure = measure.discretionary.map(|_| Measure::new(shaped));
    let measure = actual_measure.as_ref().unwrap_or(&measure);
    let count = ranges.len();
    let mut lines: Vec<Line> = ranges
        .into_iter()
        .enumerate()
        .map(|(index, clusters)| {
            // The last line and lines before a forced break stay
            // start-aligned (`text-align-last: auto`).
            let last = index + 1 == count
                || clusters
                    .end
                    .checked_sub(1)
                    .is_some_and(|end| shaped.clusters[end].is_hard_break());
            let spacing = if justify && !last {
                Spacing::for_line(shaped, measure, &clusters, max_width)
            } else {
                Spacing::default()
            };
            assemble(shaped, measure, clusters, strut, line_height, spacing)
        })
        .collect();

    let widest = lines.iter().map(|line| line.width).fold(0.0, f32::max);
    // Without a line width, lines align within the widest line.
    let box_width = if max_width.is_finite() {
        max_width
    } else {
        widest
    };
    let mut top = 0.0;
    for line in &mut lines {
        line.x = align(style.text_align, line.rtl, box_width, line.width);
        line.top = top;
        top += line.height;
    }
    drop(actual_measure);
    LineLayout {
        lines,
        paragraph,
        width: widest,
        height: top,
    }
}

// Only mixed-direction intrinsic sizing needs a scratch vector of fragments.
const MAX_REUSABLE_WIDTHS: usize = 1024;
thread_local! {
    static VISUAL_WIDTHS: RefCell<Vec<(u8, f32)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy, Default)]
struct ContentBoundary {
    end: usize,
    advance: f32,
}

impl ContentBoundary {
    fn width_after(self, start: Self) -> f32 {
        if self.end > start.end {
            self.advance - start.advance
        } else {
            0.0
        }
    }
}

#[derive(Default)]
struct MinContent {
    start: ContentBoundary,
    fit: Option<(ContentBoundary, f32)>,
    widest: f32,
}

impl MinContent {
    fn opportunity(&mut self, end: ContentBoundary, visible: ContentBoundary, forced: bool) {
        let mut width = visible.width_after(self.start);
        if width > TOLERANCE
            && let Some((fit, fitted_width)) = self.fit.take()
        {
            // With no hyphen, every earlier opportunity fit. Restart at the
            // latest one and reconsider this same boundary for the next line.
            self.widest = self.widest.max(fitted_width);
            self.start = fit;
            width = visible.width_after(self.start);
        }
        if forced || width > TOLERANCE {
            self.widest = self.widest.max(width);
            self.start = end;
            self.fit = None;
        } else {
            self.fit = Some((end, width));
        }
    }
}

fn intrinsic_streamed(
    paragraph: &ShapedParagraph,
    strut: (f32, f32),
    line_height: f32,
) -> Option<(f32, f32, f32)> {
    let mut minimum = MinContent::default();
    let mut visible = ContentBoundary::default();
    let mut advance = 0.0_f32;
    let (mut width, mut height) = (0.0_f32, 0.0);
    let mut run = None;
    let mut fragment_start = 0.0;
    let mut preceding_fragments = 0.0;
    let mut line_width = 0.0;
    let mut line_box = strut;
    let mut visible_box = strut;
    for (index, cluster) in paragraph.clusters.iter().enumerate() {
        if run != Some(cluster.run()) {
            if run.is_some() {
                preceding_fragments += (advance - fragment_start) + 0.0;
            }
            fragment_start = advance;
            run = Some(cluster.run());
            line_box = extend_line_box(line_box, &paragraph.runs[cluster.run()], line_height);
        }
        advance += cluster.advance;
        // The general breaker also defines behavior for extreme inputs whose
        // prefix overflows. Keep that path for nonfinite sums.
        if !advance.is_finite() {
            return None;
        }
        let end = ContentBoundary {
            end: index + 1,
            advance,
        };
        if !cluster.is_hanging() {
            visible = end;
            visible_box = line_box;
            line_width = preceding_fragments + ((advance - fragment_start) + 0.0);
        }
        let next = paragraph.clusters.get(end.end);
        let forced = cluster.is_hard_break() || next.is_none();
        if forced || next.is_some_and(|cluster| cluster.break_before()) {
            minimum.opportunity(end, visible, forced);
        }
        if forced {
            width = width.max(line_width);
            height += visible_box.0 + visible_box.1;
            run = None;
            preceding_fragments = 0.0;
            line_width = 0.0;
            line_box = strut;
            visible_box = strut;
        }
    }
    Some((minimum.widest, width, height))
}

/// Intrinsic widths and max-content height computed with the same advances.
pub(super) fn intrinsic_sizes(text: &ShapedText, style: &ParagraphStyle) -> (f32, f32, f32) {
    let shaped = &text.paragraph;
    let line_height = style.line_height.resolve(style.font_size);
    let strut = strut_box(text, style, line_height);
    let rtl = shaped.runs.iter().any(Run::is_rtl);
    if !rtl
        && text.discretionary.is_none()
        && shaped.hyphens.is_empty()
        && let Some(sizes) = intrinsic_streamed(shaped, strut, line_height)
    {
        return sizes;
    }

    // Zero-width greedy lines use the same fitting rules, including hyphens
    // and trailing spaces, without keeping every unbreakable segment.
    let minimum = |measure: &Measure<'_>| {
        greedy_lines(measure, 0.0)
            .map(|clusters| measure.line_width(clusters.start, clusters.end))
            .fold(0.0, f32::max)
    };
    let original = Measure::new(shaped);
    let min = if let Some(words) = text.discretionary.as_deref() {
        minimum(&Measure::with_discretionary(shaped, Some(words)))
    } else {
        minimum(&original)
    };

    let (mut width, mut height) = (0.0_f32, 0.0);
    let mut fragments = if rtl {
        VISUAL_WIDTHS.with(|slot| std::mem::take(&mut *slot.borrow_mut()))
    } else {
        Vec::new()
    };
    for line in greedy_lines(&original, f32::INFINITY) {
        let visible_end = original.visible_end(line.start, line.end);
        let mut line_box = strut;
        let mut line_width = 0.0;
        let ranges = visible_runs(shaped, line.start..visible_end);
        // Keep visual-order rounding in mixed-direction lines without
        // allocating or positioning LineFragments for intrinsic sizing.
        let reorder = rtl
            && ranges.clone().nth(1).is_some()
            && ranges.clone().any(|(run, _)| shaped.runs[run].is_rtl());
        for (run, fragment) in ranges {
            let run = &shaped.runs[run];
            line_box = extend_line_box(line_box, run, line_height);
            let mut width = original.advance(fragment.start, fragment.end) + 0.0;
            if fragment.end == visible_end && original.is_hyphenated(line.end) {
                width += original.hyphen(line.end);
            }
            if reorder {
                fragments.push((run.level, width));
            } else {
                line_width += width;
            }
        }
        if reorder {
            reorder_visual(&mut fragments, |&(level, _)| level);
            line_width = fragments.drain(..).fold(0.0, |sum, (_, width)| sum + width);
        }
        width = width.max(line_width);
        height += line_box.0 + line_box.1;
    }
    if rtl && fragments.capacity() <= MAX_REUSABLE_WIDTHS {
        VISUAL_WIDTHS.with(|slot| *slot.borrow_mut() = fragments);
    }
    (min, width, height)
}

/// Measures height without positioning glyph fragments or materializing
/// discretionary alternatives. Keep the range decision for exact-width use.
pub(super) fn measure_lines(
    text: &ShapedText,
    style: &ParagraphStyle,
    max_width: f32,
) -> MeasuredLines {
    let shaped = &text.paragraph;
    let discretionary = text
        .discretionary
        .as_deref()
        .filter(|_| max_width.is_finite());
    let measure = Measure::with_discretionary(shaped, discretionary);
    let line_height = style.line_height.resolve(style.font_size);
    let strut = strut_box(text, style, line_height);
    let justify = style.text_align == TextAlign::Justify && max_width.is_finite();
    let mut height = 0.0;
    let ranges = line_ranges(shaped, style.text_wrap_style, &measure, max_width, justify);
    for clusters in &ranges {
        let visible_end = measure.visible_end(clusters.start, clusters.end);
        let (mut above, mut below) = strut;
        let mut index = clusters.start;
        while index < visible_end {
            let run_index = measure.clusters[index].run();
            let run = &shaped.runs[run_index];
            (above, below) = extend_line_box((above, below), run, line_height);
            index = if discretionary.is_some() {
                index
                    + measure.clusters[index..visible_end]
                        .partition_point(|cluster| cluster.run() == run_index)
            } else {
                run.clusters.end.min(visible_end)
            };
        }
        height += above + below;
    }
    MeasuredLines {
        width: max_width,
        height,
        ranges,
    }
}

fn line_ranges(
    paragraph: &ShapedParagraph,
    wrap: TextWrapStyle,
    measure: &Measure<'_>,
    max_width: f32,
    justify: bool,
) -> Vec<Range<usize>> {
    match wrap {
        TextWrapStyle::Auto => break_lines(measure, max_width),
        TextWrapStyle::Balance => break_balanced(measure, max_width),
        TextWrapStyle::Pretty => {
            optimal::break_lines(paragraph, measure, max_width, &optimal::Options { justify })
        }
    }
}

/// All of `text` as one line, trailing spaces included, at `x = 0`: SVG
/// text, which positions its pieces itself and keeps the spaces between
/// them.
pub(crate) fn unbroken(text: &ShapedText, style: &ParagraphStyle) -> Line {
    let shaped = &text.paragraph;
    let measure = Measure::new(shaped);
    let line_height = style.line_height.resolve(style.font_size);
    let strut = strut_box(text, style, line_height);
    let end = shaped.clusters.len();
    assemble_until(
        shaped,
        &measure,
        0..end,
        end,
        strut,
        line_height,
        Spacing::default(),
    )
}

fn strut_box(text: &ShapedText, style: &ParagraphStyle, line_height: f32) -> (f32, f32) {
    half_leading_box(
        text.strut_ascent * style.font_size,
        text.strut_descent * style.font_size,
        line_height,
    )
}

/// Space above and below the baseline that a font occupies on a line.
fn half_leading_box(ascent: f32, descent: f32, line_height: f32) -> (f32, f32) {
    let half_leading = (line_height - (ascent + descent)) / 2.0;
    (ascent + half_leading, descent + half_leading)
}

fn extend_line_box((above, below): (f32, f32), run: &Run, line_height: f32) -> (f32, f32) {
    let (run_above, run_below) = half_leading_box(run.ascent, run.descent, line_height);
    (above.max(run_above), below.max(run_below))
}

fn visible_runs(
    paragraph: &ShapedParagraph,
    mut clusters: Range<usize>,
) -> impl Iterator<Item = (usize, Range<usize>)> + Clone + '_ {
    std::iter::from_fn(move || {
        if clusters.is_empty() {
            return None;
        }
        let run = paragraph.clusters[clusters.start].run();
        let end = paragraph.runs[run].clusters.end.min(clusters.end);
        let range = clusters.start..end;
        clusters.start = end;
        Some((run, range))
    })
}

/// One line: its fragments in visual order and its box. `spacing` is the
/// extra space after every word separator of a justified line.
fn assemble(
    paragraph: &ShapedParagraph,
    measure: &Measure<'_>,
    clusters: Range<usize>,
    strut: (f32, f32),
    line_height: f32,
    spacing: Spacing,
) -> Line {
    let visible_end = measure.visible_end(clusters.start, clusters.end);
    assemble_until(
        paragraph,
        measure,
        clusters,
        visible_end,
        strut,
        line_height,
        spacing,
    )
}

/// [`assemble`] with the clusters from `visible_end` on left out.
fn assemble_until(
    paragraph: &ShapedParagraph,
    measure: &Measure<'_>,
    clusters: Range<usize>,
    visible_end: usize,
    strut: (f32, f32),
    line_height: f32,
    spacing: Spacing,
) -> Line {
    let hyphenated = measure.is_hyphenated(clusters.end);
    // Split the visible clusters into run fragments, in logical order.
    let mut fragments = Vec::new();
    for (run, range) in visible_runs(paragraph, clusters.start..visible_end) {
        // Spaces between words count; only the line end trims them.
        let mut width = measure.advance(range.start, range.end)
            + spacing.extra_for_range(paragraph, range.clone(), visible_end);
        if hyphenated && range.end == visible_end {
            width += measure.hyphen(clusters.end);
        }
        fragments.push(LineFragment {
            run,
            clusters: range,
            x: 0.0,
            width,
        });
    }
    let (visual, width) = if fragments.len() < 2 {
        let width = 0.0 + fragments.first().map_or(0.0, |fragment| fragment.width);
        (fragments, width)
    } else {
        let levels: Vec<u8> = fragments
            .iter()
            .map(|fragment| paragraph.runs[fragment.run].level)
            .collect();
        let mut x = 0.0;
        let mut visual = Vec::with_capacity(fragments.len());
        for index in visual_order(&levels) {
            let mut fragment = fragments[index].clone();
            fragment.x = x;
            x += fragment.width;
            visual.push(fragment);
        }
        (visual, x)
    };

    let (mut above, mut below) = strut;
    for fragment in &visual {
        let run = &paragraph.runs[fragment.run];
        (above, below) = extend_line_box((above, below), run, line_height);
    }
    let text_start = paragraph
        .clusters
        .get(clusters.start)
        .map_or(0, |cluster| cluster.text().start);
    let text_end = clusters
        .end
        .checked_sub(1)
        .and_then(|last| paragraph.clusters.get(last))
        .map_or(text_start, |cluster| cluster.text().end);
    let paragraph_index = paragraph
        .paragraphs
        .partition_point(|bidi| bidi.text.end <= text_start);
    let rtl = paragraph
        .paragraphs
        .get(paragraph_index)
        .is_some_and(|bidi| bidi.text.contains(&text_start) && bidi.level % 2 == 1);
    Line {
        clusters,
        text: text_start..text_end,
        x: 0.0,
        width,
        top: 0.0,
        height: above + below,
        baseline: above,
        rtl,
        hyphenated,
        spacing,
        fragments: visual,
    }
}

/// Left edge of a line's content within `box_width`. An overflowing line is
/// start-aligned (CSS Text 3, §6.1); so are the lines of justified text that
/// are not stretched.
fn align(align: TextAlign, rtl: bool, box_width: f32, width: f32) -> f32 {
    let free = box_width - width;
    if free <= 0.0 {
        return if rtl { free } else { 0.0 };
    }
    match (align, rtl) {
        (TextAlign::Left, _)
        | (TextAlign::Start | TextAlign::Justify, false)
        | (TextAlign::End, true) => 0.0,
        (TextAlign::Right, _)
        | (TextAlign::Start | TextAlign::Justify, true)
        | (TextAlign::End, false) => free,
        (TextAlign::Center, _) => free / 2.0,
    }
}

impl LineLayout {
    /// Aligns a single line after its box width changes. The caller has
    /// already established that the line still contains the same clusters.
    pub(crate) fn realign_single_line(&mut self, style: &ParagraphStyle, max_width: f32) {
        if let [line] = self.lines.as_mut_slice() {
            let box_width = if max_width.is_finite() {
                max_width
            } else {
                self.width
            };
            line.x = align(style.text_align, line.rtl, box_width, line.width);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::CancelToken;
    use crate::limits::Limits;
    use crate::text::breaking::TOLERANCE;
    use crate::text::{
        DEFAULT_MAX_RUNS, FontOrigin, FontRegistry, RunCache, TextContext, Typesetter,
    };

    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "bundled font fixtures and test inputs are valid"
    )]
    fn justified_han_gaps_position_glyphs_across_fallback_runs() -> Result<(), crate::Error> {
        let mut fonts = FontRegistry::default();
        for font in [
            include_bytes!("../../../../../fixtures/fonts/NotoSansSC-Subset.otf").as_slice(),
            include_bytes!("../../../../../fixtures/fonts/NotoSansCJKjp-Subset.otf").as_slice(),
        ] {
            fonts.register(font.to_vec(), FontOrigin::User).unwrap();
        }
        let limits = Limits::default();
        let cancel = CancelToken::new();
        let cache = RunCache::new(DEFAULT_MAX_RUNS);
        let mut typesetter = Typesetter::new(TextContext {
            fonts: &fonts,
            runs: &cache,
            limits: &limits,
            cancel: &cancel,
            hyphenation: None,
        });
        let style = ParagraphStyle {
            max_width: 52.0,
            ..ParagraphStyle::default()
        };
        let text = typesetter
            .shape("中邊\u{e0101}文，中文中文", &style, None)
            .unwrap();
        let glyph_runs = |text_align| {
            let layout = text.lines(&ParagraphStyle {
                text_align,
                ..style.clone()
            });
            let line = &layout.lines[0];
            assert_eq!(&text.paragraph.text[line.text()], "中邊\u{e0101}文，");
            text.paragraph.glyph_runs(
                line,
                0.0,
                0.0,
                crate::display::Fill {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    opacity: 1.0,
                },
            )
        };
        let natural = glyph_runs(TextAlign::Start)?;
        let expanded = glyph_runs(TextAlign::Justify)?;
        assert_eq!(
            expanded
                .iter()
                .map(|run| run.text.as_str())
                .collect::<Vec<_>>(),
            ["中", "邊\u{e0101}", "文，"]
        );
        assert_eq!(natural.len(), expanded.len());
        // The two gaps bridge fallback runs. No extra advance belongs to
        // the comma, and the preceding ideograph and comma stay together.
        let natural_width: f32 = natural
            .iter()
            .map(|run| run.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * run.size)
            .sum();
        let gap = (style.max_width - natural_width) / 2.0;
        assert!(gap > TOLERANCE);
        for ((base, wide), (offset, added_advance)) in
            natural
                .iter()
                .zip(&expanded)
                .zip([(0.0, gap), (gap, gap), (2.0 * gap, 0.0)])
        {
            assert_eq!(base.glyphs.len(), wide.glyphs.len());
            assert!((wide.x - base.x - offset).abs() < TOLERANCE);
            for (index, (base, wide_glyph)) in base.glyphs.iter().zip(&wide.glyphs).enumerate() {
                let added = if index + 1 == wide.glyphs.len() {
                    added_advance
                } else {
                    0.0
                };
                assert_eq!(base.id, wide_glyph.id);
                assert_eq!(base.text(), wide_glyph.text());
                assert_eq!(base.x_offset, wide_glyph.x_offset);
                assert_eq!(base.y_offset, wide_glyph.y_offset);
                assert!(
                    ((wide_glyph.advance - base.advance) * wide.size - added).abs() < TOLERANCE
                );
            }
        }
        Ok(())
    }

    #[cfg(feature = "line-break-dictionaries")]
    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "bundled font fixture and test inputs are valid"
    )]
    fn thai_justification_adds_advance_only_before_eligible_clusters() -> Result<(), crate::Error> {
        let mut fonts = FontRegistry::default();
        fonts
            .register(
                include_bytes!("../../../../../fixtures/fonts/NotoSansThai-Regular.ttf").to_vec(),
                FontOrigin::Default,
            )
            .unwrap();
        let limits = Limits::default();
        let cancel = CancelToken::new();
        let cache = RunCache::new(DEFAULT_MAX_RUNS);
        let mut typesetter = Typesetter::new(TextContext {
            fonts: &fonts,
            runs: &cache,
            limits: &limits,
            cancel: &cancel,
            hyphenation: None,
        });
        let mut style = ParagraphStyle {
            language: Some("th".to_owned()),
            ..ParagraphStyle::default()
        };
        let first = "ภาษาไทยไม่มี";
        let natural_width = typesetter.paragraph(first, &style).unwrap().width();
        style.max_width = natural_width + 5.0;
        let shaped = typesetter.shape("ภาษาไทยไม่มีการ", &style, None).unwrap();
        let natural = shaped.lines(&style);
        style.text_align = TextAlign::Justify;
        let expanded = shaped.lines(&style);
        let line = &expanded.lines[0];
        assert_eq!(&shaped.paragraph.text[line.text()], first);
        assert_eq!(line.text(), natural.lines[0].text());
        assert_eq!(line.word_spacing(), 0.0);
        assert!((line.width() - style.max_width).abs() < TOLERANCE);

        let paint = |line: &Line| {
            let fill = crate::display::Fill {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                opacity: 1.0,
            };
            Ok::<_, crate::Error>(
                shaped
                    .paragraph
                    .glyph_runs(line, 0.0, 0.0, fill)?
                    .pop()
                    .unwrap(),
            )
        };
        let base = paint(&natural.lines[0])?;
        let wide = paint(line)?;
        assert_eq!(base.x, wide.x);
        assert_eq!(base.glyphs.len(), wide.glyphs.len());
        let positions = ["ภาษา".len(), "ภาษาไทย".len()];
        let extra = (style.max_width - natural.lines[0].width()) / positions.len() as f32;
        for (index, (base, wide_glyph)) in base.glyphs.iter().zip(&wide.glyphs).enumerate() {
            assert_eq!(base.id, wide_glyph.id);
            assert_eq!(base.text(), wide_glyph.text());
            assert_eq!(base.x_offset, wide_glyph.x_offset);
            assert_eq!(base.y_offset, wide_glyph.y_offset);
            let added = if wide.glyphs.get(index + 1).is_some_and(|next| {
                next.text().start == wide_glyph.text().end && positions.contains(&next.text().start)
            }) {
                extra
            } else {
                0.0
            };
            assert!(((wide_glyph.advance - base.advance) * wide.size - added).abs() < TOLERANCE);
        }
        Ok(())
    }

    #[test]
    #[allow(
        clippy::unwrap_used,
        reason = "bundled font fixtures and test inputs are valid"
    )]
    fn measured_height_matches_layout() {
        let mut fonts = FontRegistry::default();
        fonts
            .register(
                include_bytes!("../../../../../web/src/fonts/NotoSans-Regular.ttf").to_vec(),
                FontOrigin::Default,
            )
            .unwrap();
        fonts
            .register(
                include_bytes!("../../../../../fixtures/fonts/NotoNaskhArabic-Regular.ttf")
                    .to_vec(),
                FontOrigin::User,
            )
            .unwrap();
        let limits = Limits::default();
        let cancel = CancelToken::new();
        let runs = RunCache::new(DEFAULT_MAX_RUNS);
        let mut typesetter = Typesetter::new(TextContext {
            fonts: &fonts,
            runs: &runs,
            limits: &limits,
            cancel: &cancel,
            hyphenation: None,
        });
        for wrap in [
            TextWrapStyle::Auto,
            TextWrapStyle::Balance,
            TextWrapStyle::Pretty,
        ] {
            let style = ParagraphStyle {
                text_align: TextAlign::Justify,
                text_wrap_style: wrap,
                hyphens: crate::text::Hyphens::Auto,
                language: Some("en".to_owned()),
                ..ParagraphStyle::default()
            };
            for input in [
                "",
                "\n\n",
                "word مرحبا hy\u{AD}phen\n\nمرحبا space tail  \n",
                "office\nof\u{AD}fice",
                "Latin Bär\n\n1\u{00a0}2 \u{2002}\nGamma",
            ] {
                let shaped = typesetter.shape(input, &style, None).unwrap();
                for width in [0.0, 25.0, 50.0, 100.0, f32::INFINITY] {
                    let layout = shaped.lines_at(&style, width, None);
                    let measured = shaped.measure_lines(&style, width);
                    assert_eq!(measured.height.to_bits(), layout.height.to_bits());
                    assert_eq!(shaped.lines_at(&style, width, Some(measured)), layout);
                    let stale = shaped.measure_lines(&style, width + 1.0);
                    assert_eq!(shaped.lines_at(&style, width, Some(stale)), layout);
                }
                let (minimum, width, height) = shaped.intrinsic_sizes(&style);
                let measure =
                    Measure::with_discretionary(&shaped.paragraph, shaped.discretionary.as_deref());
                let expected_minimum = break_lines(&measure, 0.0)
                    .into_iter()
                    .map(|line| measure.line_width(line.start, line.end))
                    .fold(0.0, f32::max);
                assert_eq!(minimum.to_bits(), expected_minimum.to_bits());
                let layout = shaped.lines_at(&style, f32::INFINITY, None);
                assert_eq!(width.to_bits(), layout.width.to_bits());
                assert_eq!(height.to_bits(), layout.height.to_bits());
                if input.starts_with("office") {
                    assert!((minimum - shaped.lines_at(&style, 0.0, None).width).abs() < TOLERANCE);
                    assert!(minimum < width);
                    assert!(shaped.lines_at(&style, 25.0, None).paragraph.is_some());
                    assert!(layout.paragraph.is_none());
                }
            }
        }
        for (size, spacing) in [(0.0004, 0.0), (1.0, -0.3), (12.0, f32::MAX)] {
            let style = ParagraphStyle {
                font_size: size,
                letter_spacing: spacing,
                ..ParagraphStyle::default()
            };
            let shaped = typesetter
                .shape("w i f wide \u{2002}\n\n w w f", &style, None)
                .unwrap();
            let measure = Measure::new(&shaped.paragraph);
            let expected_minimum = break_lines(&measure, 0.0)
                .into_iter()
                .map(|line| measure.line_width(line.start, line.end))
                .fold(0.0, f32::max);
            let (minimum, width, height) = shaped.intrinsic_sizes(&style);
            let layout = shaped.lines_at(&style, f32::INFINITY, None);
            assert_eq!(
                minimum.to_bits(),
                expected_minimum.to_bits(),
                "{size} {spacing}"
            );
            assert_eq!(width.to_bits(), layout.width.to_bits(), "{size} {spacing}");
            assert_eq!(
                height.to_bits(),
                layout.height.to_bits(),
                "{size} {spacing}"
            );
        }
    }
}
