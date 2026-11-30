//! Turns line breaks into visual lines: hanging spaces removed, runs split at
//! the line boundaries and reordered per UAX #9 rule L2.

use std::ops::Range;

use super::{HyphenGlyphs, LineBreak, Measure};
use crate::model::{Glyph, ShapedParagraph};

/// A run fragment on a line, in visual order.
#[derive(Clone, Debug, PartialEq)]
pub struct LineItem {
    pub run: usize,
    /// Clusters in logical order; paint them reversed for RTL runs.
    pub clusters: Range<usize>,
    /// Pen position of the item's left edge, relative to the line start.
    pub x: f32,
    pub width: f32,
    /// Hyphen glyph painted at the logical end of this item.
    pub hyphen: Option<Glyph>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineLayout {
    pub line: LineBreak,
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub items: Vec<LineItem>,
}

impl LineLayout {
    pub fn height(&self) -> f32 {
        self.ascent + self.descent
    }

    /// Clusters in visual (paint) order with their pen x position.
    pub fn visual_clusters(&self, paragraph: &ShapedParagraph) -> Vec<(usize, f32)> {
        let mut result = Vec::new();
        for item in &self.items {
            let mut x = item.x;
            if paragraph.runs[item.run].is_rtl() {
                x += item.hyphen.map_or(0.0, |glyph| glyph.advance);
                for index in item.clusters.clone().rev() {
                    result.push((index, x));
                    x += paragraph.clusters[index].advance;
                }
            } else {
                for index in item.clusters.clone() {
                    result.push((index, x));
                    x += paragraph.clusters[index].advance;
                }
            }
        }
        result
    }
}

pub fn layout_lines(
    paragraph: &ShapedParagraph,
    lines: &[LineBreak],
    hyphens: &HyphenGlyphs,
) -> Vec<LineLayout> {
    let measure = Measure::new(paragraph);
    lines
        .iter()
        .map(|line| layout_line(paragraph, &measure, line, hyphens))
        .collect()
}

fn layout_line(
    paragraph: &ShapedParagraph,
    measure: &Measure,
    line: &LineBreak,
    hyphens: &HyphenGlyphs,
) -> LineLayout {
    let visible_end = measure.visible_end(line.start, line.end);
    // Split the visible clusters into run fragments (logical order).
    let mut items: Vec<LineItem> = Vec::new();
    let mut levels: Vec<u8> = Vec::new();
    let mut index = line.start;
    while index < visible_end {
        let run = paragraph.clusters[index].run;
        let end = paragraph.runs[run].clusters.end.min(visible_end);
        items.push(LineItem {
            run,
            clusters: index..end,
            x: 0.0,
            width: paragraph.width(index..end),
            hyphen: None,
        });
        levels.push(paragraph.runs[run].level);
        index = end;
    }
    if line.hyphenated
        && let Some(last) = items.last_mut()
    {
        last.hyphen = hyphens[last.run];
        last.width += last.hyphen.map_or(0.0, |glyph| glyph.advance);
    }

    // UAX #9 L2: reverse sequences at each level from the highest to the
    // lowest odd level.
    let mut order: Vec<usize> = (0..items.len()).collect();
    if let (Some(&max), Some(&min)) = (levels.iter().max(), levels.iter().min()) {
        let lowest_odd = if min % 2 == 1 { min } else { min + 1 };
        let mut level = max;
        while level >= lowest_odd && level > 0 {
            let mut start = 0;
            while start < order.len() {
                if levels[order[start]] >= level {
                    let mut end = start;
                    while end < order.len() && levels[order[end]] >= level {
                        end += 1;
                    }
                    order[start..end].reverse();
                    start = end;
                } else {
                    start += 1;
                }
            }
            level -= 1;
        }
    }

    let mut x = 0.0;
    let mut visual = Vec::with_capacity(items.len());
    for item_index in order {
        let mut item = items[item_index].clone();
        item.x = x;
        x += item.width;
        visual.push(item);
    }
    let (ascent, descent) = paragraph
        .runs
        .iter()
        .filter(|run| run.clusters.start < line.end && run.clusters.end > line.start)
        .fold((0.0f32, 0.0f32), |(ascent, descent), run| {
            (ascent.max(run.ascent), descent.max(run.descent))
        });
    LineLayout {
        line: *line,
        width: x,
        ascent,
        descent,
        items: visual,
    }
}
