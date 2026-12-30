//! Space between the letters of a text that belongs to neither of them: the
//! padding, borders and margins of the spans around some of it. It becomes
//! part of the clusters next to it, so that lines break, stretch and align
//! with it like with the text itself.

use std::ops::Range;

use super::bidi::reorder_visual;
use super::discretionary::{Discretionary, Fragment};
use super::hyphenation::is_soft_hyphen;
use super::model::{Cluster, ClusterFlags, Glyph, ShapedParagraph, ShapedText};

/// Space beside the cluster that has the byte `offset` of a text, in points.
/// It can be negative.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Inset {
    pub(crate) offset: usize,
    pub(crate) left: f32,
    pub(crate) right: f32,
}

impl Inset {
    /// The cluster of `clusters` that has it. They are in logical order.
    fn cluster(self, clusters: &[Cluster]) -> Option<usize> {
        clusters
            .partition_point(|cluster| cluster.text().start <= self.offset)
            .checked_sub(1)
            .filter(|&index| self.offset < clusters[index].text().end)
    }

    fn add(self, clusters: &mut [Cluster], glyphs: &mut [Glyph], size: f32) {
        let Some(index) = self.cluster(clusters) else {
            return;
        };
        let cluster = &mut clusters[index];
        cluster.advance += self.left + self.right;
        // The glyphs are in paint order and as wide as the cluster.
        let glyphs = glyphs.get_mut(cluster.glyphs()).unwrap_or(&mut []);
        if let Some(first) = glyphs.first_mut() {
            first.x_offset += self.left / size;
            first.advance += self.left / size;
        }
        if let Some(last) = glyphs.last_mut() {
            last.advance += self.right / size;
        }
    }
}

impl ShapedText {
    /// Adds `inset` in all shapes that the text can have on a line.
    pub(crate) fn add_inset(&mut self, inset: Inset) {
        let Some(index) = inset.cluster(&self.paragraph.clusters) else {
            return;
        };
        let run = self.paragraph.clusters[index].run();
        let Some(size) = self.paragraph.runs.get(run).map(|run| run.size) else {
            return;
        };
        if size <= 0.0 {
            return;
        }
        self.paragraph.add_inset(inset, size);
        if let Some(overflow) = &mut self.overflow {
            overflow.alternative.add_inset(inset, size);
        }
        if let Some(words) = &mut self.discretionary {
            words.add_inset(inset, index, size);
        }
        self.keep_hyphen_out(inset, index);
    }

    /// A line does not end with an automatic hyphen after the space at the
    /// right of the cluster `index`: it would be outside of the box.
    fn keep_hyphen_out(&mut self, inset: Inset, index: usize) {
        let paragraph = &self.paragraph;
        if inset.right == 0.0 || is_soft_hyphen(&paragraph.text, &paragraph.clusters[index]) {
            return;
        }
        let end = paragraph.clusters[index].text().end;
        let overflow = self.overflow.iter_mut();
        let overflow = overflow.map(|overflow| &mut overflow.alternative.clusters);
        let words = self
            .discretionary
            .iter_mut()
            .map(|words| &mut words.clusters);
        for clusters in std::iter::once(&mut self.paragraph.clusters)
            .chain(overflow)
            .chain(words)
        {
            let next = clusters.partition_point(|cluster| cluster.text().start < end);
            if let Some(next) = clusters.get_mut(next)
                && next.is_hyphenation_point()
            {
                next.set_flag(ClusterFlags::HYPHEN, false);
                next.set_flag(ClusterFlags::BREAK_BEFORE, false);
            }
        }
    }
}

impl ShapedParagraph {
    fn add_inset(&mut self, inset: Inset, size: f32) {
        inset.add(&mut self.clusters, &mut self.glyphs, size);
    }
}

impl Discretionary {
    /// Adds `inset`, which belongs to the cluster `index` of the paragraph,
    /// to the parts of the word there. How much wider or narrower a part is
    /// at the start of a line stays the same.
    fn add_inset(&mut self, inset: Inset, index: usize, size: f32) {
        inset.add(&mut self.clusters, &mut [], size);
        if let Some(word) = self.word_at(index) {
            for Fragment { clusters, glyphs } in [&mut word.prefix, &mut word.suffix] {
                inset.add(clusters, glyphs, size);
            }
        }
    }
}

impl ShapedParagraph {
    /// A byte of the cluster at the left and of the one at the right end of
    /// `runs`, if all of them are on one line. White space at the ends does
    /// not count, unless there is nothing else.
    pub(crate) fn visual_ends(&self, runs: Range<usize>) -> Option<[usize; 2]> {
        self.ends_of(runs.clone(), |cluster| !cluster.is_hanging())
            .or_else(|| self.ends_of(runs, |_| true))
    }

    fn ends_of(&self, runs: Range<usize>, counts: impl Fn(&Cluster) -> bool) -> Option<[usize; 2]> {
        let counts = |cluster: &&Cluster| {
            !cluster.is_hard_break() && !cluster.glyphs().is_empty() && counts(cluster)
        };
        let clusters = |run: usize| {
            let run = self.runs.get(run)?;
            Some((run, self.clusters.get(run.clusters.clone())?))
        };
        let mut order: Vec<usize> = runs.collect();
        reorder_visual(&mut order, |&run| self.runs[run].level);
        let has_end = |run: &&usize| {
            clusters(**run).is_some_and(|(_, found)| found.iter().any(|c| counts(&c)))
        };
        let end = |run: usize, is_right: bool| {
            let (run, found) = clusters(run)?;
            // Text that goes to the left starts at its right end. A cluster
            // can have another shape of several clusters, of which the last
            // one is at the end.
            if is_right == run.is_rtl() {
                found
                    .iter()
                    .find(counts)
                    .map(|cluster| cluster.text().start)
            } else {
                found
                    .iter()
                    .rfind(counts)
                    .map(|cluster| cluster.text().end - 1)
            }
        };
        let (first, last) = (order.iter().find(has_end)?, order.iter().rfind(has_end)?);
        Some([end(*first, false)?, end(*last, true)?])
    }
}
