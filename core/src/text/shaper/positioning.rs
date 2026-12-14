use std::cell::Cell;

use crate::fonts::sfnt::Location;
use crate::fonts::sfnt::layout::{ClassDefinition, GlyphDefinitions, Layout, Lookup};

use super::font::find_record;
use super::matching::{Filter, PreparedLookup, contextual, coverage};
use super::{
    AttachKind, Direction, Glyph, LookupStep, MAX_LOOKUP_DEPTH, Position, Work, i16_at, offset,
    u16_at,
};

pub(super) struct Settings<'a> {
    pub(super) defs: Option<GlyphDefinitions<'a>>,
    pub(super) location: &'a Location,
    pub(super) direction: Direction,
}

// A simple PairPos lookup changes only the first glyph's horizontal advance.
// Each slot checks both IDs. A collision just replaces a previous result.
#[derive(Clone, Copy, Default)]
struct Pair {
    ids: [u16; 2],
    adjustment: i16,
    cost: u8,
}

pub(super) struct PairCache([Cell<Pair>; 256]);

impl Default for PairCache {
    fn default() -> Self {
        Self(std::array::from_fn(|_| Cell::default()))
    }
}

impl PairCache {
    pub(super) fn supports(lookup: Lookup<'_>) -> bool {
        let count = lookup.subtable_count();
        (1..=4).contains(&count)
            && (0..count).all(|sub| {
                matches!(lookup.subtable(sub as u16), Some((2, data))
                if u16_at(data, 4) == Some(4) && u16_at(data, 6) == Some(0))
            })
    }
}

pub(super) fn apply<'a>(
    layout: Layout<'a>,
    settings: Settings<'a>,
    items: &[Glyph],
    pos: &mut [Position],
    work: &mut Work,
    steps: &[LookupStep],
) -> Option<()> {
    let mut buffer = Buffer {
        layout,
        settings,
        items,
        pos,
        work,
    };
    for step in steps {
        let Some(lookup) = layout.lookup(step.index) else {
            buffer.work.spend(buffer.items.len())?;
            continue;
        };
        let prepared = PreparedLookup::new(lookup, buffer.settings.defs, step.starts.as_deref());
        let pairs = step
            .pairs
            .as_deref()
            .filter(|_| prepared.filter.has_stable_classes());
        let mut i = 0;
        while i < buffer.items.len() {
            buffer.work.step()?;
            if !prepared.accepts(&buffer.items[i], buffer.work) {
                i += 1;
            } else if let Some(cache) = pairs {
                buffer.kern(&prepared, i, cache);
                i += 1;
            } else {
                i = buffer.apply_at(&prepared, i, 0).unwrap_or(i + 1);
            }
        }
        if buffer.work.remaining == 0 {
            return None;
        }
    }
    Some(())
}

struct Buffer<'a, 'g> {
    layout: Layout<'a>,
    settings: Settings<'a>,
    items: &'g [Glyph],
    pos: &'g mut [Position],
    work: &'g mut Work,
}

impl Buffer<'_, '_> {
    fn kern(&mut self, prepared: &PreparedLookup<'_, '_>, at: usize, cache: &PairCache) {
        let Some(&next) = self.items.get(at + 1) else {
            self.apply_at(prepared, at, 0);
            return;
        };
        // Never reuse across ignored scalars. A skipped mark can also make
        // the second member of a pair depend on a later glyph.
        if !next.ligated && super::unicode::is_default_ignorable(next.scalar.ch) {
            self.apply_at(prepared, at, 0);
            return;
        }
        let ids = [self.items[at].id, next.id];
        let slot = &cache.0[(usize::from(ids[0]) * 31 + usize::from(ids[1])) & 255];
        let found = slot.get();
        if found.cost != 0 && found.ids == ids {
            let _ = self.work.spend(usize::from(found.cost));
            let advance = &mut self.pos[at].x_advance;
            *advance = advance.saturating_add(i32::from(found.adjustment));
            return;
        }
        let before = self.pos[at].x_advance;
        let budget = self.work.remaining;
        self.apply_at(prepared, at, 0);
        let after = self.pos[at].x_advance;
        // A saturated result no longer tells us the exact signed adjustment.
        if self.work.remaining != 0
            && !matches!(after, i32::MIN | i32::MAX)
            && !prepared.filter.skips(next)
            && let Some(adjustment) = after
                .checked_sub(before)
                .and_then(|v| i16::try_from(v).ok())
        {
            // At most four subtables and one adjacent glyph per subtable.
            slot.set(Pair {
                ids,
                adjustment,
                cost: (budget - self.work.remaining) as u8,
            });
        }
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
        Some(if format2 == 0 { at + 1 } else { second + 1 })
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

        let mut index = at;
        let expect_mark = kind == 6;
        let base = loop {
            index = filter.next(self.items, index, -1, self.work)?;
            let glyph = self.items[index];
            if (filter.class(glyph) == 3) == expect_mark {
                break (index, glyph, bases.index(glyph.id())?);
            }
            if expect_mark {
                return None;
            }
        };
        let (parent, base, base_index) = base;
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
            if kind == 6 {
                let mark = self.items[at];
                if mark.ligature != base.ligature
                    || (mark.ligature != 0
                        && base.component != 0
                        && mark.component != 0
                        && mark.component != base.component)
                {
                    return None;
                }
            }
            (bases_data, base_index)
        };
        let row = usize::from(row).checked_mul(usize::from(classes))? + usize::from(class);
        let to_anchor = self.anchor(offset(anchors, 2usize.checked_add(row.checked_mul(2)?)?)?)?;
        let mark = &mut self.pos[at];
        mark.x_offset = to_anchor.0.saturating_sub(from_anchor.0);
        mark.y_offset = to_anchor.1.saturating_sub(from_anchor.1);
        mark.attach = Some((parent, AttachKind::Mark));
        Some(at + 1)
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
        let (ex, ey) = self.anchor(offset(data, 8 + usize::from(prev_row) * 4)?)?;
        let (enx, eny) = self.anchor(offset(data, 6 + usize::from(at_row) * 4)?)?;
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
            (
                preceding,
                at,
                enx.saturating_sub(ex),
                eny.saturating_sub(ey),
            )
        } else {
            (
                current,
                prev,
                ex.saturating_sub(enx),
                ey.saturating_sub(eny),
            )
        };
        if self.settings.direction == Direction::TopToBottom {
            child.x_offset = x;
        } else {
            child.y_offset = y;
        }
        child.attach = Some((parent, AttachKind::Cursive));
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
        for (index, lookup) in matched.actions {
            if depth + 1 < MAX_LOOKUP_DEPTH
                && let Some(&position) = matched.input.get(index)
                && let Some(nested) = self.layout.lookup(lookup)
            {
                let prepared = PreparedLookup::new(nested, self.settings.defs, None);
                if prepared.accepts(&self.items[position], self.work) {
                    self.apply_at(&prepared, position, depth + 1);
                }
            }
        }
        Some(*matched.input.last()? + 1)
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

    fn anchor(&self, anchor: &[u8]) -> Option<(i32, i32)> {
        let format = u16_at(anchor, 0)?;
        if !(1..=3).contains(&format) {
            return None;
        }
        let x = i32::from(i16_at(anchor, 2)?);
        let y = i32::from(i16_at(anchor, 4)?);
        if format == 3 {
            Some((
                x.saturating_add(offset(anchor, 6).map_or(0, |device| self.device(device))),
                y.saturating_add(offset(anchor, 8).map_or(0, |device| self.device(device))),
            ))
        } else {
            Some((x, y))
        }
    }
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
