//! A single break inside a Latin ligature in a standalone shaping run. The
//! breakers see two word parts with the original whole-word advance unless
//! a line starts or ends at the discretionary boundary. The original clusters
//! survive every unused break.

use std::ops::Range;

use super::TextContext;
use super::analysis::Analysis;
use super::hyphenation::hyphen_character;
use super::model::{Cluster, ClusterFlags, Glyph, ShapedParagraph};
use super::run_cache::MAX_CACHED_RUN_BYTES;
use super::shaping::Shaper;
use super::style::{Hyphens, ParagraphStyle};
use crate::error::Error;

const SOFT_HYPHEN: char = '\u{AD}';

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Discretionary {
    /// Word parts stand in for the original clusters during measurement.
    pub(super) clusters: Vec<Cluster>,
    /// At a line start, use the shaped suffix instead of its share of the
    /// whole word's advance. The prefix already has its broken advance.
    pub(super) start_adjustments: Vec<f32>,
    words: Vec<Word>,
}

#[derive(Debug, Clone, PartialEq)]
struct Word {
    original: Range<usize>,
    boundary: usize,
    prefix: Fragment,
    suffix: Fragment,
}

#[derive(Debug, Clone, PartialEq)]
struct Fragment {
    clusters: Vec<Cluster>,
    glyphs: Vec<Glyph>,
}

impl Fragment {
    fn new(mut shaped: ShapedParagraph, offset: usize, first: &Cluster) -> Self {
        shaped.clusters[0].set_flag(ClusterFlags::BREAK_BEFORE, first.break_before());
        shaped.clusters[0].set_flag(ClusterFlags::HYPHEN, first.is_hyphenation_point());
        for cluster in &mut shaped.clusters {
            let text = cluster.text();
            *cluster = cluster.relocate(
                offset + text.start..offset + text.end,
                cluster.glyphs(),
                first.run(),
            );
        }
        Self {
            clusters: shaped.clusters,
            glyphs: shaped.glyphs,
        }
    }
}

pub(super) fn prepare(
    context: TextContext<'_>,
    base: &mut ShapedParagraph,
    shaper: &mut Shaper<'_>,
    style: &ParagraphStyle,
    mut points: Vec<(Range<usize>, usize)>,
) -> Result<Option<Box<Discretionary>>, Error> {
    if style.hyphens == Hyphens::None {
        return Ok(None);
    }
    if base.text.contains(SOFT_HYPHEN) {
        let mut start = 0;
        for token in base.text.split_inclusive(char::is_whitespace) {
            let word = token.trim_end_matches(char::is_whitespace);
            if let Some((before, after)) = word.split_once(SOFT_HYPHEN)
                && !before.is_empty()
                && !after.is_empty()
                && !after.contains(SOFT_HYPHEN)
            {
                points.push((
                    start..start + word.len(),
                    start + before.len() + SOFT_HYPHEN.len_utf8(),
                ));
            }
            start += token.len();
        }
    }
    points.sort_unstable_by_key(|(word, _)| word.start);
    let mut output = Discretionary {
        clusters: Vec::new(),
        start_adjustments: Vec::new(),
        words: Vec::new(),
    };
    let mut analysis = Analysis::default();
    let mut original_end = 0;
    for (word, split) in points {
        context.cancel.check()?;
        // Rechecking the original and shaping each side is bounded to
        // short words whose fragment shapes can reuse the run cache.
        if word.len() > MAX_CACHED_RUN_BYTES {
            continue;
        }
        let (Ok(first), Ok(end)) = (boundary(base, word.start), boundary(base, word.end)) else {
            continue;
        };
        if first < original_end
            || first == end
            || split <= word.start
            || split >= word.end
            || !base.text.is_char_boundary(split)
            || boundary(base, split).is_ok()
            || !base.text[word.clone()]
                .chars()
                .all(|c| c.is_alphabetic() || c == SOFT_HYPHEN)
        {
            continue;
        }
        let before = &base.text[word.start..split];
        let manual = before.ends_with(SOFT_HYPHEN);
        let original = &base.clusters[first..end];
        let run_index = original[0].run();
        let run = &base.runs[run_index];
        if run.is_rtl()
            || run.script != *b"Latn"
            // Within a larger run, the selected break could also change
            // neighboring glyphs via contextual lookups or kerning.
            || run.clusters != (first..end)
            || original[1..].iter().any(|cluster| cluster.break_before())
            || !shaper.permits_discretionary(word.clone(), split, manual)
        {
            continue;
        }
        let Some((hyphen, glyph)) = hyphen_character(context.fonts, run.font) else {
            continue;
        };
        let mut shape = |text| {
            context.cancel.check()?;
            shaper.discretionary_run(context.fonts, context.runs, &mut analysis, text, style, run)
        };
        // A standalone word is a valid substitution only if it preserves
        // the clusters, glyphs and positioning from the original run.
        let whole = shape(&base.text[word.clone()])?;
        if whole.clusters.len() != original.len()
            || !whole
                .clusters
                .iter()
                .zip(original)
                .all(|(independent, paragraph)| {
                    independent.text().start + word.start == paragraph.text().start
                        && independent.text().end + word.start == paragraph.text().end
                        && independent.advance == paragraph.advance
                        && whole.cluster_glyphs(independent) == base.cluster_glyphs(paragraph)
                })
        {
            continue;
        }
        let prefix_text = before.strip_suffix(SOFT_HYPHEN).unwrap_or(before);
        let mut with_hyphen = prefix_text.to_owned();
        with_hyphen.push(hyphen);
        let mut prefix = shape(&with_hyphen)?;
        let Some(mut separator) = prefix.clusters.pop() else {
            continue;
        };
        // The break reuses the normal painted hyphen. Keep combinations in
        // which shaping chose that same standalone glyph and placement.
        let glyphs = prefix.cluster_glyphs(&separator);
        if separator.text().start != prefix_text.len()
            || !matches!(glyphs, [shaped] if shaped.id == glyph.id
                && shaped.x_offset == glyph.x_offset && shaped.y_offset == glyph.y_offset
                && ((shaped.advance - glyph.advance) * run.size).abs() <= 1e-4)
        {
            continue;
        }
        prefix.glyphs.truncate(separator.glyphs().start);
        if manual {
            let glyph = separator.glyphs().start;
            separator = separator.relocate(
                separator.text().start..before.len(),
                glyph..glyph,
                separator.run(),
            );
            separator.advance = 0.0;
            prefix.clusters.push(separator);
        }
        let suffix = shape(&base.text[split..word.end])?;
        let whole_width: f32 = original.iter().map(|cluster| cluster.advance).sum();
        let prefix_width: f32 = prefix.clusters.iter().map(|cluster| cluster.advance).sum();
        let suffix_width: f32 = suffix.clusters.iter().map(|cluster| cluster.advance).sum();
        let hyphen_width = glyph.advance * run.size;
        if prefix
            .clusters
            .first()
            .is_none_or(|cluster| cluster.text().start != 0)
            || suffix
                .clusters
                .first()
                .is_none_or(|cluster| cluster.text().start != 0)
            || ![prefix_width, suffix_width, whole_width]
                .into_iter()
                .all(f32::is_finite)
            || prefix_width < 0.0
            || prefix_width > whole_width
            || suffix_width < 0.0
            // Either part wider than the whole word would increase its
            // min-content width rather than give layout a narrower option.
            || prefix_width + hyphen_width > whole_width
            || suffix_width > whole_width
        {
            continue;
        }
        let base_suffix_width = whole_width - prefix_width;
        output
            .clusters
            .extend_from_slice(&base.clusters[original_end..first]);
        let boundary = output.clusters.len() + 1;
        let mut prefix_cluster = original[0].relocate(word.start..split, 0..0, run_index);
        prefix_cluster.advance = prefix_width;
        let suffix_flags = ClusterFlags::BREAK_BEFORE.with(ClusterFlags::HYPHEN, true);
        output.clusters.extend([
            prefix_cluster,
            Cluster::new(
                split..word.end,
                0..0,
                run_index,
                base_suffix_width,
                suffix_flags,
            ),
        ]);
        output.start_adjustments.resize(boundary, 0.0);
        output
            .start_adjustments
            .push(suffix_width - base_suffix_width);
        output.words.push(Word {
            original: first..end,
            boundary,
            prefix: Fragment::new(prefix, word.start, &original[0]),
            suffix: Fragment::new(suffix, split, &output.clusters[boundary]),
        });
        if base.hyphens.is_empty() {
            base.hyphens.resize(base.runs.len(), None);
        }
        base.hyphens[run_index] = Some(glyph);
        original_end = end;
    }
    if output.words.is_empty() {
        return Ok(None);
    }
    output
        .clusters
        .extend_from_slice(&base.clusters[original_end..]);
    Ok(Some(Box::new(output)))
}

/// Cluster boundary at a byte offset, including the end of the paragraph.
fn boundary(paragraph: &ShapedParagraph, offset: usize) -> Result<usize, usize> {
    if offset == paragraph.text.len() {
        Ok(paragraph.clusters.len())
    } else {
        paragraph
            .clusters
            .binary_search_by_key(&offset, |cluster| cluster.text().start)
    }
}

impl Discretionary {
    /// Replace the words whose virtual boundary was chosen, then remap all
    /// ranges to the real clusters (even if no word needed replacing).
    pub(super) fn materialize(
        &self,
        base: &ShapedParagraph,
        ranges: &mut [Range<usize>],
    ) -> Option<Box<ShapedParagraph>> {
        let selected = self.words.iter().filter(|word| {
            ranges
                .binary_search_by_key(&word.boundary, |range| range.end)
                .is_ok()
        });
        let mut words = selected.peekable();
        let replacement = words.peek().is_some().then(|| {
            let mut output = ShapedParagraph {
                text: base.text.clone(),
                runs: base.runs.clone(),
                clusters: Vec::with_capacity(base.clusters.len()),
                glyphs: Vec::with_capacity(base.glyphs.len()),
                paragraphs: base.paragraphs.clone(),
                missing: base.missing.clone(),
                hyphens: base.hyphens.clone(),
            };
            let mut start = 0;
            for word in words {
                output.append_clusters(&base.clusters[start..word.original.start], &base.glyphs);
                output.append_clusters(&word.prefix.clusters, &word.prefix.glyphs);
                output.append_clusters(&word.suffix.clusters, &word.suffix.glyphs);
                start = word.original.end;
            }
            output.append_clusters(&base.clusters[start..], &base.glyphs);
            let mut end = 0;
            for (index, run) in output.runs.iter_mut().enumerate() {
                let start = end;
                while output
                    .clusters
                    .get(end)
                    .is_some_and(|cluster| cluster.run() == index)
                {
                    end += 1;
                }
                run.clusters = start..end;
            }
            Box::new(output)
        });
        let actual = replacement.as_deref().unwrap_or(base);
        let index = |virtual_index: usize| {
            let offset = self
                .clusters
                .get(virtual_index)
                .map_or(base.text.len(), |cluster| cluster.text().start);
            actual
                .clusters
                .partition_point(|cluster| cluster.text().start < offset)
        };
        for range in ranges {
            *range = index(range.start)..index(range.end);
        }
        replacement
    }
}

impl ShapedParagraph {
    fn append_clusters(&mut self, clusters: &[Cluster], glyphs: &[Glyph]) {
        for cluster in clusters {
            let start = self.glyphs.len();
            self.glyphs.extend_from_slice(&glyphs[cluster.glyphs()]);
            self.clusters.push(cluster.relocate(
                cluster.text(),
                start..self.glyphs.len(),
                cluster.run(),
            ));
        }
    }
}
