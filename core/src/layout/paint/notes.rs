//! The icons of notes: in the corners of boxes and next to texts.

use std::ops::Range;
use std::sync::Arc;

use super::Painter;
use super::shapes::Bounds;
use crate::display::{ArtifactKind, ContentKey};
use crate::layout::inline::InlineContent;
use crate::layout::text::TextLeaf;
use crate::layout::tree::BoxId;
use crate::notes::{ICON_SIZE, NoteArea};
use crate::text::{Line, LineFragment, Run, ShapedParagraph};

/// The space between an icon and the edges of its box or the next icon.
const GAP: f32 = 2.0;
/// The space between the edges of a page and its icons.
const PAGE_INSET: f32 = 12.0;
/// How far an icon is above the baseline of its text, in ems.
const RAISE: f32 = 0.5;
/// How much of the text before a note has to be visible.
const TEXT_END: f32 = 1.0;

impl Painter<'_, '_> {
    /// The notes of the page box `root`, on the first page of its template.
    pub(super) fn page_notes(&mut self, root: BoxId, width: f32) {
        let area = Bounds {
            x: PAGE_INSET,
            y: PAGE_INSET,
            width: width - 2.0 * PAGE_INSET,
            height: ICON_SIZE,
        };
        self.corner_notes(root, self.tree.notes.of_page(root), area);
    }

    /// The notes of box `id` with the border box `bounds`.
    pub(super) fn box_notes(&mut self, id: BoxId, bounds: Bounds) {
        let area = Bounds {
            x: bounds.x + GAP,
            y: bounds.y + GAP,
            width: bounds.width - 2.0 * GAP,
            height: bounds.height,
        };
        self.corner_notes(id, self.tree.notes.of(id), area);
    }

    /// The `notes` of box `id`, from the top right corner of `area` to the
    /// left, then in more rows.
    fn corner_notes(&mut self, id: BoxId, notes: Range<u32>, area: Bounds) {
        if !self.tree.node(id).visible {
            return;
        }
        let step = ICON_SIZE + GAP;
        let group = notes.start;
        let right = area.x + area.width - ICON_SIZE;
        let (mut x, mut y) = (right, area.y);
        for index in notes {
            if x < area.x && x < right {
                x = right;
                y += step;
            }
            let icon = Bounds {
                x,
                y,
                width: ICON_SIZE,
                height: ICON_SIZE,
            };
            self.note(index, group, icon, icon);
            x -= step;
        }
    }

    /// The notes in lines `range` of `leaf`, the text of box `id`. The content
    /// of the box starts at `x`, and `top` is the top of the first of them.
    pub(super) fn text_notes(
        &mut self,
        inline: &InlineContent,
        leaf: &TextLeaf,
        paragraph: &ShapedParagraph,
        range: Range<usize>,
        (x, top): (f32, f32),
    ) {
        let lines = &leaf.lines.lines;
        let places = leaf.note_places().unwrap_or_default();
        let before =
            |end: usize| places.partition_point(|&place| line_of(paragraph, lines, place) < end);
        // The text has no line that could be on another page without them.
        let shown = if lines.is_empty() {
            0..inline.notes.len()
        } else {
            before(range.start)..before(range.end)
        };
        let first_top = lines.get(range.start).map_or(0.0, |line| line.top);
        let mut finder = Places::new(paragraph, lines);
        let mut previous = None;
        for index in shown {
            let Some(note) = inline.notes.get(index) else {
                break;
            };
            let style = &inline.styles[note.style];
            if !style.visible {
                continue;
            }
            let place = finder.after(places.get(index).copied().unwrap_or(0));
            let (line_x, baseline) = lines.get(place.line).map_or((0.0, 0.0), |line| {
                (line.x, line.top - first_top + line.baseline)
            });
            // Notes at the same place are next to each other.
            let (shift, group) = match previous {
                Some((last, shift, group)) if last == place => (shift + ICON_SIZE, group),
                _ => (0.0, note.index),
            };
            previous = Some((place, shift, group));
            let left = if place.is_rtl {
                place.x - ICON_SIZE - shift
            } else {
                place.x + shift
            };
            let raise = RAISE * style.paragraph.style.font_size;
            let icon = Bounds {
                x: x + line_x + left,
                y: top + baseline - raise - ICON_SIZE,
                width: ICON_SIZE,
                height: ICON_SIZE,
            };
            // A note is visible with the end of its text, also if that is
            // where a clip ends.
            let text_end = Bounds {
                x: x + line_x + place.x - TEXT_END,
                width: 2.0 * TEXT_END,
                ..icon
            };
            self.note(note.index, group, icon, icon.union(text_end));
        }
    }

    /// Note `index` with its `icon`, if some of `area` is visible. `group` is
    /// the first note at the same place.
    fn note(&mut self, index: u32, group: u32, icon: Bounds, area: Bounds) {
        // Rows that are painted again say nothing new.
        if self.repeated.is_some() || self.artifact == Some(ArtifactKind::Pagination) {
            return;
        }
        let Some(note) = self.tree.notes.get(index) else {
            return;
        };
        if self.visible_link_area(area).is_none() {
            return;
        }
        // Icons stay upright in turned boxes.
        let shown = self
            .transform()
            .map_or(icon, |matrix| icon.transform(matrix));
        self.notes.push(NoteArea {
            x: shown.x + (shown.width - ICON_SIZE) / 2.0,
            y: shown.y + (shown.height - ICON_SIZE) / 2.0,
            group,
            note: Arc::clone(note),
            key: ContentKey::Note(index),
        });
    }
}

/// Moves the icons of `notes` onto a page of this size. Those of one place
/// move together, so that none of them covers another.
pub(super) fn keep_on_page(notes: &mut [NoteArea], width: f32, height: f32) {
    let (right, bottom) = (width - ICON_SIZE, height - ICON_SIZE);
    for group in notes.chunk_by_mut(|note, next| note.group == next.group) {
        let x = way_back(group.iter().map(|note| note.x), right);
        let y = way_back(group.iter().map(|note| note.y), bottom);
        for note in group {
            note.x = (note.x + x).min(right).max(0.0);
            note.y = (note.y + y).min(bottom).max(0.0);
        }
    }
}

/// How far `edges` have to move to be between zero and `last`.
fn way_back(edges: impl Iterator<Item = f32>, last: f32) -> f32 {
    let ends = (f32::INFINITY, f32::NEG_INFINITY);
    let (start, end) = edges.fold(ends, |(start, end), edge| (start.min(edge), end.max(edge)));
    if start < 0.0 {
        -start
    } else {
        (last - end).min(0.0).max(-start)
    }
}

/// Where the text before a note ends.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    line: usize,
    /// Relative to the left edge of the line.
    x: f32,
    is_rtl: bool,
}

/// Finds the places of notes, which are in the order of the text. Each one is
/// found from the one before.
struct Places<'a> {
    paragraph: &'a ShapedParagraph,
    lines: &'a [Line],
    /// The line of the last place.
    line: Option<usize>,
    /// Its fragments from the last place on, in the reverse order of the text.
    fragments: Vec<&'a LineFragment>,
    /// Where the visible text of the line ends.
    visible_end: usize,
    /// How much of the text of the next fragment is before the last place,
    /// and its width.
    measured: (usize, f32),
}

impl<'a> Places<'a> {
    fn new(paragraph: &'a ShapedParagraph, lines: &'a [Line]) -> Self {
        Self {
            paragraph,
            lines,
            line: None,
            fragments: Vec::new(),
            visible_end: 0,
            measured: (0, 0.0),
        }
    }

    /// The place after the first `end` bytes of the paragraph. What is not
    /// shown, such as text after an ellipsis, counts as the end of its line.
    fn after(&mut self, end: usize) -> Place {
        let line = line_of(self.paragraph, self.lines, end);
        let Some(shown) = self.lines.get(line) else {
            return Place {
                line,
                x: 0.0,
                is_rtl: false,
            };
        };
        if self.line != Some(line) {
            self.line = Some(line);
            self.fragments = shown.fragments.iter().collect();
            let start = |fragment: &&LineFragment| std::cmp::Reverse(fragment.clusters.start);
            self.fragments.sort_by_key(start);
            self.visible_end = self.fragments.first().map_or(0, |last| last.clusters.end);
            self.measured = (0, 0.0);
        }
        let is_rtl = shown.rtl;
        let Some(cluster) = last_cluster(self.paragraph, end) else {
            let x = if is_rtl { shown.width } else { 0.0 };
            return Place { line, x, is_rtl };
        };
        while self
            .fragments
            .pop_if(|fragment| fragment.clusters.end <= cluster)
            .is_some()
        {}
        let next = self.fragments.last();
        let Some(fragment) = next.filter(|fragment| fragment.clusters.contains(&cluster)) else {
            let x = if is_rtl { 0.0 } else { shown.width };
            return Place { line, x, is_rtl };
        };
        let (measured, width) = self.measured;
        let (start, width) = if measured > fragment.clusters.start {
            (measured, width)
        } else {
            (fragment.clusters.start, 0.0)
        };
        let more = start..(cluster + 1).max(start);
        let end = more.end;
        let mut width = width + self.paragraph.width_in(shown, more, self.visible_end);
        self.measured = (end, width);
        if end == shown.clusters.end {
            width += self.paragraph.hyphen_width(shown);
        }
        let is_rtl = self
            .paragraph
            .runs
            .get(fragment.run)
            .is_some_and(Run::is_rtl);
        let x = if is_rtl {
            fragment.x + fragment.width - width
        } else {
            fragment.x + width
        };
        Place { line, x, is_rtl }
    }
}

/// The last cluster in the first `end` bytes of `paragraph`.
fn last_cluster(paragraph: &ShapedParagraph, end: usize) -> Option<usize> {
    let clusters = &paragraph.clusters;
    clusters
        .partition_point(|cluster| cluster.text().start < end)
        .checked_sub(1)
}

/// The line that shows the end of the first `end` bytes of `paragraph`.
fn line_of(paragraph: &ShapedParagraph, lines: &[Line], end: usize) -> usize {
    let cluster = last_cluster(paragraph, end).unwrap_or(0);
    lines
        .partition_point(|line| line.clusters.start <= cluster)
        .saturating_sub(1)
}
