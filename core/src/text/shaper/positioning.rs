use crate::fonts::sfnt::Location;
use crate::fonts::sfnt::layout::{ClassDefinition, Coverage, GlyphDefinitions, Layout, Lookup};

use super::accel::{CompiledLookup, GlyphDigest};
use super::font::find_record;
use super::matching::{
    Classes, Filter, IGNORE_CLASSES, IGNORE_MARKS, Joiners, MARK, PreparedLookup, contextual,
    coverage,
};
use super::{
    AttachKind, Direction, Glyph, LookupStep, MAX_LOOKUP_DEPTH, Position, Work, i16_at, offset,
    u16_at,
};

pub(super) struct Settings<'a> {
    pub(super) defs: Option<GlyphDefinitions<'a>>,
    pub(super) classes: Classes<'a>,
    pub(super) location: &'a Location,
    pub(super) direction: Direction,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply<'a>(
    layout: Layout<'a>,
    settings: Settings<'a>,
    items: &[Glyph],
    pos: &mut [Position],
    run_digest: GlyphDigest,
    run_class_mask: u8,
    has_ignorable: bool,
    work: &mut Work,
    steps: &[LookupStep],
) -> Option<bool> {
    let mut buffer = Buffer {
        layout,
        settings,
        items,
        pos,
        work,
        has_attach: false,
        joiners: Joiners::default(),
    };
    for step in steps {
        buffer.joiners = step.joiners;
        if let Some(compiled) = step.starts.as_deref()
            && (!compiled.first.intersects(run_digest)
                || compiled
                    .second
                    .is_some_and(|sec| !sec.intersects(run_digest)))
        {
            buffer.work.spend(
                buffer
                    .items
                    .len()
                    .saturating_mul(1 + usize::from(compiled.subtable_count)),
            )?;
            continue;
        }
        if let Some(pairs) = step.pairs.as_deref()
            && buffer.settings.direction != Direction::TopToBottom
        {
            if !has_ignorable && !Filter::flags_may_skip_run(pairs.flags, run_class_mask) {
                buffer.work.spend(
                    buffer
                        .items
                        .len()
                        .saturating_mul(1 + pairs.subtable_count()),
                )?;
                pairs.apply_slice(buffer.items, buffer.pos);
                continue;
            }
            if let Some(lookup) = layout.lookup(step.index) {
                let prepared = buffer.prepare(lookup, step.starts.as_deref());
                let subtables = pairs.subtable_count();
                let mut i = 0;
                while i < buffer.items.len() {
                    buffer.work.step()?;
                    if !prepared.accepts(&buffer.items[i], buffer.work) {
                        i += 1;
                        continue;
                    }
                    let Some(second) = prepared.filter.next(buffer.items, i, 1, buffer.work) else {
                        let _ = buffer.work.spend(subtables);
                        i += 1;
                        continue;
                    };
                    let _ = buffer.work.spend(subtables);
                    let Some(adj) = pairs.kern(buffer.items[i].id, buffer.items[second].id) else {
                        i += 1;
                        continue;
                    };
                    let adv = &mut buffer.pos[i].x_advance;
                    *adv = adv.saturating_add(i32::from(adj));
                    // See `pair`.
                    i = second;
                }
                if buffer.work.remaining == 0 {
                    return None;
                }
                continue;
            }
        }
        let Some(lookup) = layout.lookup(step.index) else {
            buffer.work.spend(buffer.items.len())?;
            continue;
        };
        let prepared = buffer.prepare(lookup, step.starts.as_deref());
        let mut i = 0;
        while i < buffer.items.len() {
            buffer.work.step()?;
            if !prepared.accepts(&buffer.items[i], buffer.work) {
                i += 1;
            } else {
                i = buffer.apply_at(&prepared, i, 0).unwrap_or(i + 1);
            }
        }
        if buffer.work.remaining == 0 {
            return None;
        }
    }
    Some(buffer.has_attach)
}

struct Buffer<'a, 'g> {
    layout: Layout<'a>,
    settings: Settings<'a>,
    items: &'g [Glyph],
    pos: &'g mut [Position],
    work: &'g mut Work,
    has_attach: bool,
    /// The joiners that the features of the current lookup leave to the
    /// font, which also hold for the lookups that it calls.
    joiners: Joiners,
}

impl<'a> Buffer<'a, '_> {
    fn prepare<'p>(
        &self,
        lookup: Lookup<'a>,
        compiled: Option<&'p CompiledLookup>,
    ) -> PreparedLookup<'a, 'p> {
        let mut prepared =
            PreparedLookup::new(lookup, self.settings.defs, self.settings.classes, compiled);
        prepared.filter = prepared.filter.positioning(self.joiners);
        prepared
    }

    fn apply_at(
        &mut self,
        prepared: &PreparedLookup<'_, '_>,
        at: usize,
        depth: usize,
    ) -> Option<usize> {
        let lookup = prepared.lookup;
        let filter = prepared.filter;
        for sub in 0..lookup.subtable_count() {
            self.work.step()?;
            let Some((op, data)) = lookup.subtable(sub as u16) else {
                continue;
            };
            let next = match op {
                1 => self.single(data, at),
                2 => self.pair(data, at, filter),
                3 => self.cursive(data, at, filter),
                4..=6 => self.mark(data, at, filter, op),
                7 | 8 => self.context(data, at, filter, op == 8, depth),
                _ => None,
            };
            if next.is_some() {
                return next;
            }
        }
        None
    }

    fn single(&mut self, data: &[u8], at: usize) -> Option<usize> {
        let index = coverage(data, 2)?.index(self.items[at].id())?;
        let format = u16_at(data, 4)?;
        let start = match u16_at(data, 0)? {
            1 => 6,
            2 if index < u16_at(data, 6)? => 8 + usize::from(index) * value_size(format)?,
            _ => return None,
        };
        let value = self.value(data, start, format, data)?;
        apply_value(&mut self.pos[at], value, self.settings.direction);
        Some(at + 1)
    }

    fn pair(&mut self, data: &[u8], at: usize, filter: Filter<'_>) -> Option<usize> {
        let index = coverage(data, 2)?.index(self.items[at].id())?;
        let second = filter.next(self.items, at, 1, self.work)?;
        let format1 = u16_at(data, 4)?;
        let format2 = u16_at(data, 6)?;
        let size1 = value_size(format1)?;
        let stride = size1 + value_size(format2)?;
        let (values, start) = match u16_at(data, 0)? {
            1 if index < u16_at(data, 8)? => {
                let set = offset(data, 10 + usize::from(index) * 2)?;
                let width = stride + 2;
                let len = usize::from(u16_at(set, 0)?).min(set.len().saturating_sub(2) / width);
                (
                    set,
                    find_record(set, 2, len, width, self.items[second].id)? + 2,
                )
            }
            2 => {
                let a = ClassDefinition::read(offset(data, 8)?)
                    .ok()?
                    .class(self.items[at].id());
                let b = ClassDefinition::read(offset(data, 10)?)
                    .ok()?
                    .class(self.items[second].id());
                let count = u16_at(data, 14)?;
                if a >= u16_at(data, 12)? || b >= count {
                    return None;
                }
                let index = usize::from(a)
                    .checked_mul(usize::from(count))?
                    .checked_add(usize::from(b))?;
                (data, 16usize.checked_add(index.checked_mul(stride)?)?)
            }
            _ => return None,
        };
        let a = self.value(values, start, format1, values)?;
        let b = self.value(values, start + size1, format2, values)?;
        apply_value(&mut self.pos[at], a, self.settings.direction);
        apply_value(&mut self.pos[second], b, self.settings.direction);
        // Like in HarfRust, which follows HarfBuzz, the next pair starts with
        // the second glyph, or after it if it has moved. The lookup does not
        // start at the glyphs that it skipped.
        Some(if format2 == 0 { second } else { second + 1 })
    }

    fn mark(&mut self, data: &[u8], at: usize, filter: Filter<'_>, kind: u16) -> Option<usize> {
        if u16_at(data, 0)? != 1 {
            return None;
        }
        let mark = coverage(data, 2)?.index(self.items[at].id())?;
        let bases = coverage(data, 4)?;
        let classes = u16_at(data, 6)?;
        let marks = offset(data, 8)?;
        let bases_data = offset(data, 10)?;
        if mark >= u16_at(marks, 0)? {
            return None;
        }
        let mark_at = 2 + usize::from(mark) * 4;
        let class = u16_at(marks, mark_at)?;
        if class >= classes {
            return None;
        }
        let from_anchor = self.anchor(offset(marks, mark_at + 2)?)?;

        let parent = if kind == 6 {
            self.previous_mark(at, filter)?
        } else {
            self.mark_base(at, filter, bases, kind == 5)?
        };
        let base = self.items[parent];
        let base_index = bases.index(base.id())?;
        if base_index >= u16_at(bases_data, 0)? {
            return None;
        }
        let (anchors, row) = if kind == 5 {
            let ligature = offset(bases_data, 2 + usize::from(base_index) * 2)?;
            let components = u16_at(ligature, 0)?;
            let mut selected = components.checked_sub(1)?;
            let mark = self.items[at];
            if mark.ligature != 0 && mark.ligature == base.ligature && mark.component > 0 {
                selected = (mark.component - 1).min(selected);
            }
            (ligature, selected)
        } else {
            (bases_data, base_index)
        };
        let row = usize::from(row).checked_mul(usize::from(classes))? + usize::from(class);
        let to_anchor = self.anchor(offset(anchors, 2usize.checked_add(row.checked_mul(2)?)?)?)?;
        let mark = &mut self.pos[at];
        mark.x_offset = round(to_anchor.0 - from_anchor.0);
        mark.y_offset = round(to_anchor.1 - from_anchor.1);
        mark.attach = Some((parent, AttachKind::Mark));
        self.has_attach = true;
        Some(at + 1)
    }

    /// The letter or ligature that carries the mark at `at`: the glyph before
    /// the marks. The lookup does not hide it, whatever its flags skip.
    fn mark_base(
        &mut self,
        at: usize,
        filter: Filter<'_>,
        bases: Coverage<'_>,
        ligature: bool,
    ) -> Option<usize> {
        let filter = filter.with_flags(IGNORE_MARKS);
        let mut index = at;
        loop {
            index = filter.next(self.items, index, -1, self.work)?;
            if self.carries_marks(index, ligature) || bases.index(self.items[index].id()).is_some()
            {
                return Some(index);
            }
        }
    }

    /// Whether marks belong to the glyph at `index` rather than to one before
    /// it: of the glyphs that replace one glyph, the first one carries them.
    fn carries_marks(&self, index: usize, ligature: bool) -> bool {
        let glyph = self.items[index];
        if !glyph.multiplied || glyph.component == 0 {
            return true;
        }
        // Lookups can part the glyphs, or put a mark between them.
        !ligature
            && index.checked_sub(1).is_none_or(|before| {
                let before = self.items[before];
                !before.multiplied
                    || self.settings.classes.of(before) == MARK
                    || before.ligature != glyph.ligature
                    || before.component != glyph.component - 1
            })
    }

    /// The mark before the one at `at` on the same letter or component.
    fn previous_mark(&mut self, at: usize, filter: Filter<'_>) -> Option<usize> {
        let filter = filter.with_flags(filter.flags & !IGNORE_CLASSES);
        let index = filter.next(self.items, at, -1, self.work)?;
        let (mark, before) = (self.items[at], self.items[index]);
        let together = if mark.ligature == before.ligature {
            mark.ligature == 0 || mark.component == before.component
        } else {
            // One of the two may be a ligature itself.
            [mark, before]
                .iter()
                .any(|glyph| glyph.ligature != 0 && glyph.component == 0)
        };
        (filter.class(before) == MARK && together).then_some(index)
    }

    fn cursive(&mut self, data: &[u8], at: usize, filter: Filter<'_>) -> Option<usize> {
        if u16_at(data, 0)? != 1 {
            return None;
        }
        let coverage = coverage(data, 2)?;
        let at_row = coverage.index(self.items[at].id())?;
        let prev = filter.next(self.items, at, -1, self.work)?;
        let prev_row = coverage.index(self.items[prev].id())?;
        let count = u16_at(data, 4)?;
        if prev_row >= count || at_row >= count {
            return None;
        }
        let exit = self.anchor(offset(data, 8 + usize::from(prev_row) * 4)?)?;
        let entry = self.anchor(offset(data, 6 + usize::from(at_row) * 4)?)?;
        // The glyphs are moved by the rounded distance between the anchors,
        // and their advances end at the rounded anchors.
        let (x, y) = (round(entry.0 - exit.0), round(entry.1 - exit.1));
        let (ex, ey) = (round(exit.0), round(exit.1));
        let (enx, eny) = (round(entry.0), round(entry.1));
        let (before, tail) = self.pos.split_at_mut(at);
        let preceding = &mut before[prev];
        let current = &mut tail[0];
        match self.settings.direction {
            Direction::LeftToRight => {
                preceding.x_advance = ex.saturating_add(preceding.x_offset);
                let d = enx.saturating_add(current.x_offset);
                current.x_advance = current.x_advance.saturating_sub(d);
                current.x_offset = current.x_offset.saturating_sub(d);
            }
            Direction::RightToLeft => {
                let d = ex.saturating_add(preceding.x_offset);
                preceding.x_advance = preceding.x_advance.saturating_sub(d);
                preceding.x_offset = preceding.x_offset.saturating_sub(d);
                current.x_advance = enx.saturating_add(current.x_offset);
            }
            Direction::TopToBottom => {
                preceding.y_advance = ey.saturating_add(preceding.y_offset);
                let d = eny.saturating_add(current.y_offset);
                current.y_advance = current.y_advance.saturating_sub(d);
                current.y_offset = current.y_offset.saturating_sub(d);
            }
        }
        let (child, parent, x, y) = if filter.flags & 1 != 0 {
            (prev, at, x, y)
        } else {
            (at, prev, x.saturating_neg(), y.saturating_neg())
        };
        let vertical = self.settings.direction == Direction::TopToBottom;
        reverse_cursive(self.pos, child, parent, vertical);
        let position = &mut self.pos[child];
        if vertical {
            position.x_offset = x;
        } else {
            position.y_offset = y;
        }
        position.attach = Some((parent, AttachKind::Cursive));
        // A parent that hung off the child no longer does, as in HarfRust.
        let position = &mut self.pos[parent];
        if position.attach.is_some_and(|(other, _)| other == child) {
            position.attach = None;
            if vertical {
                position.x_offset = 0;
            } else {
                position.y_offset = 0;
            }
        }
        self.has_attach = true;
        Some(at + 1)
    }

    fn context(
        &mut self,
        data: &[u8],
        at: usize,
        filter: Filter<'_>,
        chain: bool,
        depth: usize,
    ) -> Option<usize> {
        let matched = contextual(data, chain, self.items, at, filter, self.work)?;
        let input = matched.input();
        for (index, lookup) in matched.actions() {
            if depth + 1 < MAX_LOOKUP_DEPTH
                && let Some(&position) = input.get(index)
                && let Some(nested) = self.layout.lookup(lookup)
            {
                // As in substitutions, the action has chosen the glyph, even
                // if the nested lookup skips its like.
                let prepared = self.prepare(nested, None);
                self.apply_at(&prepared, position, depth + 1);
            }
        }
        Some(matched.end())
    }

    fn value(&self, data: &[u8], mut at: usize, fields: u16, table: &[u8]) -> Option<[i32; 4]> {
        let mut value = [0; 4];
        for (i, slot) in value.iter_mut().enumerate() {
            if fields & (1 << i) != 0 {
                *slot = i32::from(i16_at(data, at)?);
                at += 2;
            }
        }
        for (i, slot) in value.iter_mut().enumerate() {
            if fields & (0x10 << i) != 0 {
                let index = usize::from(u16_at(data, at)?);
                if index != 0
                    && let Some(device) = table.get(index..)
                {
                    *slot = slot.saturating_add(self.device(device));
                }
                at += 2;
            }
        }
        Some(value)
    }

    fn device(&self, data: &[u8]) -> i32 {
        if u16_at(data, 4) != Some(0x8000) {
            return 0;
        }
        u16_at(data, 0)
            .zip(u16_at(data, 2))
            .and_then(|(outer, inner)| {
                self.settings
                    .defs?
                    .variation_delta(outer, inner, self.settings.location)
            })
            .unwrap_or(0)
    }

    /// The point of an anchor. Like HarfRust, it keeps the deltas of
    /// variations fractional, and the distances between anchors are rounded.
    fn anchor(&self, anchor: &[u8]) -> Option<(f32, f32)> {
        let format = u16_at(anchor, 0)?;
        if !(1..=3).contains(&format) {
            return None;
        }
        let mut x = f32::from(i16_at(anchor, 2)?);
        let mut y = f32::from(i16_at(anchor, 4)?);
        if format == 3 {
            x += offset(anchor, 6).map_or(0.0, |device| self.fractional_device(device));
            y += offset(anchor, 8).map_or(0.0, |device| self.fractional_device(device));
        }
        Some((x, y))
    }

    /// [`Self::device`] before rounding.
    fn fractional_device(&self, data: &[u8]) -> f32 {
        if u16_at(data, 4) != Some(0x8000) {
            return 0.0;
        }
        u16_at(data, 0)
            .zip(u16_at(data, 2))
            .and_then(|(outer, inner)| {
                self.settings
                    .defs?
                    .fractional_variation_delta(outer, inner, self.settings.location)
            })
            .unwrap_or(0.0)
    }
}

/// Rounds a distance in font units like HarfRust, half up.
fn round(value: f32) -> i32 {
    (f64::from(value) + 0.5).floor() as i32
}

fn value_size(format: u16) -> Option<usize> {
    (format & 0xFF00 == 0).then_some(format.count_ones() as usize * 2)
}

fn apply_value(pos: &mut Position, [x, y, dx, dy]: [i32; 4], direction: Direction) {
    pos.x_offset = pos.x_offset.saturating_add(x);
    pos.y_offset = pos.y_offset.saturating_add(y);
    if direction == Direction::TopToBottom {
        pos.y_advance = pos.y_advance.saturating_sub(dy);
    } else {
        pos.x_advance = pos.x_advance.saturating_add(dx);
    }
}

/// Turns the chain of cursive attachments from `child` around before it hangs
/// off `parent`, so that the glyphs of the chain hang off the child, like in
/// HarfRust.
fn reverse_cursive(pos: &mut [Position], child: usize, parent: usize, vertical: bool) {
    // HarfRust follows the chain at most this many links.
    const LINKS: usize = 65;
    let mut links = Vec::new();
    let mut i = child;
    for _ in 0..LINKS {
        let Some((next, AttachKind::Cursive)) = pos[i].attach else {
            break;
        };
        pos[i].attach = None;
        if next >= pos.len() || next == parent {
            break;
        }
        links.push((i, next));
        i = next;
    }
    for (i, next) in links.into_iter().rev() {
        if vertical {
            pos[next].x_offset = pos[i].x_offset.saturating_neg();
        } else {
            pos[next].y_offset = pos[i].y_offset.saturating_neg();
        }
        pos[next].attach = Some((i, AttachKind::Cursive));
    }
}

/// Moves the attached glyphs along with those that carry them.
///
/// They end up where the glyph that carries them does. HarfRust reads the
/// distance of that glyph from the baseline when a mark is attached, and leaves
/// the mark there if a later lookup moves the glyph.
pub(super) fn resolve_attachments(pos: &mut [Position], direction: Direction) {
    if pos.iter().all(|position| position.attach.is_none()) {
        return;
    }
    let mut origins = vec![(0i32, 0i32); pos.len()];
    let (mut x, mut y) = (0i32, 0i32);
    for i in 0..pos.len() {
        let i = if direction == Direction::RightToLeft {
            pos.len() - 1 - i
        } else {
            i
        };
        origins[i] = (x, y);
        x = x.saturating_add(pos[i].x_advance);
        y = y.saturating_add(pos[i].y_advance);
    }
    let mut state = vec![0; pos.len()];
    let mut chain = Vec::new();
    for start in 0..pos.len() {
        let mut i = start;
        while state[i] == 0 {
            state[i] = 1;
            chain.push(i);
            let Some(parent) = pos[i]
                .attach
                .map(|(parent, _)| parent)
                .filter(|&p| p < pos.len())
            else {
                break;
            };
            i = parent;
        }
        while let Some(i) = chain.pop() {
            if let Some((parent, kind)) = pos[i].attach
                && state.get(parent) == Some(&2)
            {
                let preceding = pos[parent];
                let child = &mut pos[i];
                match kind {
                    AttachKind::Mark => {
                        child.x_offset = child
                            .x_offset
                            .saturating_add(preceding.x_offset)
                            .saturating_add(origins[parent].0.saturating_sub(origins[i].0));
                        child.y_offset = child
                            .y_offset
                            .saturating_add(preceding.y_offset)
                            .saturating_add(origins[parent].1.saturating_sub(origins[i].1));
                    }
                    AttachKind::Cursive if direction == Direction::TopToBottom => {
                        child.x_offset = child.x_offset.saturating_add(preceding.x_offset);
                    }
                    AttachKind::Cursive => {
                        child.y_offset = child.y_offset.saturating_add(preceding.y_offset);
                    }
                }
            }
            state[i] = 2;
        }
    }
}
