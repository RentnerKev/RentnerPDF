use crate::fonts::sfnt::Location;
use crate::fonts::sfnt::layout::{ClassDefinition, Coverage, GlyphDefinitions, Layout};

use super::accel::GlyphDigest;
use super::font::find_record;
use super::matching::{
    Classes, Filter, IGNORE_CLASSES, IGNORE_MARKS, MARK, PreparedLookup, contextual, coverage,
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
    };
    for step in steps {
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
                let prepared = PreparedLookup::new(
                    lookup,
                    buffer.settings.defs,
                    buffer.settings.classes,
                    step.starts.as_deref(),
                );
                let subtables = pairs.subtable_count();
                for i in 0..buffer.items.len() {
                    buffer.work.step()?;
                    if !prepared.accepts(&buffer.items[i], buffer.work) {
                        continue;
                    }
                    let Some(second) = prepared.filter.next(buffer.items, i, 1, buffer.work) else {
                        let _ = buffer.work.spend(subtables);
                        continue;
                    };
                    let _ = buffer.work.spend(subtables);
                    if let Some(adj) = pairs.kern(buffer.items[i].id, buffer.items[second].id)
                        && adj != 0
                    {
                        let adv = &mut buffer.pos[i].x_advance;
                        *adv = adv.saturating_add(i32::from(adj));
                    }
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
        let prepared = PreparedLookup::new(
            lookup,
            buffer.settings.defs,
            buffer.settings.classes,
            step.starts.as_deref(),
        );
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
}

impl Buffer<'_, '_> {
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
        mark.x_offset = to_anchor.0.saturating_sub(from_anchor.0);
        mark.y_offset = to_anchor.1.saturating_sub(from_anchor.1);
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
        let filter = filter.positioning();
        let matched = contextual(data, chain, self.items, at, filter, self.work)?;
        let input = matched.input();
        for (index, lookup) in matched.actions() {
            if depth + 1 < MAX_LOOKUP_DEPTH
                && let Some(&position) = input.get(index)
                && let Some(nested) = self.layout.lookup(lookup)
            {
                // As in substitutions, the action has chosen the glyph, even
                // if the nested lookup skips its like.
                let prepared =
                    PreparedLookup::new(nested, self.settings.defs, self.settings.classes, None);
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
