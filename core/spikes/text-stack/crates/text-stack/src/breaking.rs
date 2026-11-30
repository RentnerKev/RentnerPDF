//! Our own line breaker, shared by both variants.
//!
//! It only consumes [`ShapedParagraph`]: cluster advances, UAX #14 break
//! opportunities and white space flags. Hyphenation is a hook
//! ([`Hyphenator`]); hypher implements it for German and English.

mod greedy;
mod hyphenation;
mod lines;
mod optimal;

pub use greedy::break_greedy;
pub use hyphenation::{Hyphenator, HypherHyphenator};
pub use lines::{LineItem, LineLayout, layout_lines};
pub use optimal::{OptimalParams, break_optimal};

use crate::model::{Glyph, ShapedParagraph};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakKind {
    /// UAX #14 soft wrap opportunity.
    Soft,
    /// Hyphenation point: the line gets a hyphen glyph.
    Hyphen,
    /// Hard line break.
    Mandatory,
}

/// A possible line end before cluster `cluster`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Breakpoint {
    pub cluster: usize,
    pub kind: BreakKind,
}

/// One line: clusters `start..end` in logical order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineBreak {
    pub start: usize,
    pub end: usize,
    pub hyphenated: bool,
}

/// Statistics of the hyphenation hook, reported by the spike.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HyphenationStats {
    pub words: usize,
    pub points: usize,
    /// Points that fall inside a shaped cluster (for example a ligature) and
    /// would need reshaping to be usable.
    pub inside_cluster: usize,
}

/// Collects break opportunities in logical order (without the paragraph end).
pub fn breakpoints(
    paragraph: &ShapedParagraph,
    hyphenator: Option<&dyn Hyphenator>,
) -> (Vec<Breakpoint>, HyphenationStats) {
    let clusters = &paragraph.clusters;
    let mut points = Vec::new();
    let mut stats = HyphenationStats::default();
    let mut word_start = 0;
    let mut positions = Vec::new();
    for index in 1..=clusters.len() {
        let at_end = index == clusters.len();
        let mandatory = clusters[index - 1].mandatory_break_after;
        let soft = !at_end && clusters[index].break_before;
        if !(at_end || mandatory || soft) {
            continue;
        }
        if let Some(hyphenator) = hyphenator {
            hyphenate_word(
                paragraph,
                word_start..index,
                hyphenator,
                &mut positions,
                &mut points,
                &mut stats,
            );
        }
        if !at_end {
            let kind = if mandatory {
                BreakKind::Mandatory
            } else {
                BreakKind::Soft
            };
            points.push(Breakpoint {
                cluster: index,
                kind,
            });
        }
        word_start = index;
    }
    (points, stats)
}

fn hyphenate_word(
    paragraph: &ShapedParagraph,
    clusters: std::ops::Range<usize>,
    hyphenator: &dyn Hyphenator,
    positions: &mut Vec<usize>,
    points: &mut Vec<Breakpoint>,
    stats: &mut HyphenationStats,
) {
    // Trim trailing spaces and punctuation; only hyphenate plain words.
    let slice = &paragraph.clusters[clusters.clone()];
    let start = slice[0].text.start;
    let end = slice[slice.len() - 1].text.end;
    let word = paragraph.text[start..end].trim_end_matches(|c: char| !c.is_alphabetic());
    if word.chars().count() < 5 || !word.chars().all(char::is_alphabetic) {
        return;
    }
    stats.words += 1;
    positions.clear();
    hyphenator.hyphenate(word, positions);
    for &offset in positions.iter() {
        stats.points += 1;
        let byte = start + offset;
        match slice.binary_search_by_key(&byte, |cluster| cluster.text.start) {
            Ok(local) => points.push(Breakpoint {
                cluster: clusters.start + local,
                kind: BreakKind::Hyphen,
            }),
            Err(_) => stats.inside_cluster += 1,
        }
    }
}

/// Prefix sums used by both breakers.
pub(crate) struct Measure {
    /// `advance[i]` = width of clusters `0..i`.
    advance: Vec<f32>,
    /// `space[i]` = width of hanging spaces in `0..i`.
    space: Vec<f32>,
    /// `trim[i]` = start of the trailing space sequence ending at `i`.
    trim: Vec<usize>,
}

impl Measure {
    pub(crate) fn new(paragraph: &ShapedParagraph) -> Self {
        let count = paragraph.clusters.len();
        let mut advance = Vec::with_capacity(count + 1);
        let mut space = Vec::with_capacity(count + 1);
        let mut trim = Vec::with_capacity(count + 1);
        advance.push(0.0);
        space.push(0.0);
        trim.push(0);
        for (index, cluster) in paragraph.clusters.iter().enumerate() {
            advance.push(advance[index] + cluster.advance);
            space.push(
                space[index]
                    + if cluster.is_space {
                        cluster.advance
                    } else {
                        0.0
                    },
            );
            trim.push(if cluster.is_space {
                trim[index]
            } else {
                index + 1
            });
        }
        Self {
            advance,
            space,
            trim,
        }
    }

    /// Visible width of `start..end` (trailing spaces hang).
    pub(crate) fn width(&self, start: usize, end: usize) -> f32 {
        let end = self.trim[end].max(start);
        self.advance[end] - self.advance[start]
    }

    /// Width of the inner (non-trailing) spaces of `start..end`.
    pub(crate) fn inner_space(&self, start: usize, end: usize) -> f32 {
        let end = self.trim[end].max(start);
        self.space[end] - self.space[start]
    }

    pub(crate) fn visible_end(&self, start: usize, end: usize) -> usize {
        self.trim[end].max(start)
    }
}

/// Hyphen glyph per run, provided by the variant's shaper.
pub type HyphenGlyphs = Vec<Option<Glyph>>;

pub(crate) fn hyphen_width(
    paragraph: &ShapedParagraph,
    hyphens: &HyphenGlyphs,
    point: &Breakpoint,
) -> f32 {
    if point.kind != BreakKind::Hyphen {
        return 0.0;
    }
    let run = paragraph.clusters[point.cluster - 1].run;
    hyphens[run].map_or(0.0, |glyph| glyph.advance)
}
