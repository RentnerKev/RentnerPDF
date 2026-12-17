use crate::fonts::sfnt::layout::{GlyphDefinitions, Layout};

use super::accel::GlyphDigest;
use super::matching::{Atom, Filter, PreparedLookup, contextual, coverage};
use super::scripts::{ScriptKind, reposition_reph};
use super::{Glyph, LookupStep, MAX_CONTEXT, MAX_LOOKUP_DEPTH, RunKey, Work, offset, u16_at};

#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    layout: Layout<'_>,
    defs: Option<GlyphDefinitions<'_>>,
    gdef_classes: Option<&[u8]>,
    items: &mut Vec<Glyph>,
    run_digest: &mut GlyphDigest,
    work: &mut Work,
    steps: &[LookupStep],
    key: &RunKey<'_>,
) -> Option<bool> {
    let count = items.len();
    let mut buffer = Buffer {
        layout,
        defs,
        gdef_classes,
        items,
        work,
        serial: count as u32 + 1,
        limit: count.saturating_mul(16).saturating_add(32).min(1 << 20),
        mutated: false,
    };
    let kind = ScriptKind::of(key.script);
    let mut reordered = false;
    let mut any_mutated = false;
    for step in steps {
        if !reordered
            && step.stage >= 10
            && matches!(
                kind,
                ScriptKind::Indic | ScriptKind::Universal | ScriptKind::Myanmar | ScriptKind::Khmer
            )
        {
            reposition_reph(buffer.items);
            reordered = true;
        }
        if let Some(compiled) = step.starts.as_deref()
            && (!compiled.first.intersects(*run_digest)
                || compiled
                    .second
                    .is_some_and(|sec| !sec.intersects(*run_digest)))
        {
            buffer.work.spend(
                buffer
                    .items
                    .len()
                    .saturating_mul(1 + usize::from(compiled.subtable_count)),
            )?;
            continue;
        }
        let Some(lookup) = layout.lookup(step.index) else {
            continue;
        };
        let compiled = step.starts.as_deref();
        let prepared = PreparedLookup::new(lookup, defs, gdef_classes, compiled);
        let reverse = compiled.map_or_else(
            || lookup.lookup_type() == 8 || lookup.subtable(0).is_some_and(|(op, _)| op == 8),
            |c| c.reverse,
        );
        buffer.mutated = false;
        if reverse {
            for i in (0..buffer.items.len()).rev() {
                buffer.work.step()?;
                if (step.forms == 0 || step.forms & buffer.items[i].scalar.form.bit() != 0)
                    && prepared.accepts(&buffer.items[i], buffer.work)
                {
                    buffer.apply_at(&prepared, i, 0);
                }
            }
        } else {
            let mut i = 0;
            while i < buffer.items.len() {
                buffer.work.step()?;
                if (step.forms == 0 || step.forms & buffer.items[i].scalar.form.bit() != 0)
                    && prepared.accepts(&buffer.items[i], buffer.work)
                {
                    i = buffer.apply_at(&prepared, i, 0).unwrap_or(i + 1);
                } else {
                    i += 1;
                }
            }
        }
        if buffer.work.remaining == 0 {
            return None;
        }
        if buffer.mutated {
            any_mutated = true;
            let mut digest = GlyphDigest::EMPTY;
            for glyph in buffer.items.iter() {
                digest.add(glyph.id);
            }
            *run_digest = digest;
        }
    }
    if !reordered
        && matches!(
            kind,
            ScriptKind::Indic | ScriptKind::Universal | ScriptKind::Myanmar | ScriptKind::Khmer
        )
    {
        reposition_reph(buffer.items);
    }
    Some(any_mutated)
}

struct Buffer<'a, 'g> {
    layout: Layout<'a>,
    defs: Option<GlyphDefinitions<'a>>,
    gdef_classes: Option<&'a [u8]>,
    items: &'g mut Vec<Glyph>,
    work: &'g mut Work,
    serial: u32,
    limit: usize,
    mutated: bool,
}

impl Buffer<'_, '_> {
    fn apply_at(
        &mut self,
        prepared: &PreparedLookup<'_, '_>,
        index: usize,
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
                1 => self.single(data, index),
                2 => self.multiple(data, index),
                3 => self.alternate(data, index),
                4 => self.ligature(data, index, filter),
                5 | 6 => self.context(data, op == 6, index, filter, depth),
                8 if depth == 0 => self.reverse(data, index, filter),
                _ => None,
            };
            if next.is_some() {
                return next;
            }
        }
        None
    }

    fn single(&mut self, data: &[u8], at: usize) -> Option<usize> {
        let glyph = self.items[at];
        let index = coverage(data, 2)?.index(glyph.id())?;
        let id = match u16_at(data, 0)? {
            1 => glyph.id.wrapping_add(u16_at(data, 4)?),
            2 if index < u16_at(data, 4)? => u16_at(data, 6 + usize::from(index) * 2)?,
            _ => return None,
        };
        self.set(at, id);
        Some(at + 1)
    }

    fn sequence<'a>(&self, data: &'a [u8], at: usize) -> Option<&'a [u8]> {
        if u16_at(data, 0)? != 1 {
            return None;
        }
        let row = coverage(data, 2)?.index(self.items[at].id())?;
        if row >= u16_at(data, 4)? {
            return None;
        }
        offset(data, 6 + usize::from(row) * 2)
    }

    fn multiple(&mut self, data: &[u8], at: usize) -> Option<usize> {
        let row = self.sequence(data, at)?;
        let count = usize::from(u16_at(row, 0)?);
        if count > MAX_CONTEXT || self.items.len().saturating_add(count) > self.limit {
            return None;
        }
        let original = self.items[at];
        if count == 1 {
            self.set(at, u16_at(row, 2)?);
            return Some(at + 1);
        }
        self.work.spend((self.items.len() - at).div_ceil(128))?;
        self.mutated = true;
        if count == 0 {
            if let Some(next) = self.items.get_mut(at + 1) {
                next.scalar.cluster = next.scalar.cluster.min(original.scalar.cluster);
            }
            self.items.remove(at);
            return Some(at);
        }
        let mut glyphs = Vec::with_capacity(count);
        for i in 0..count {
            self.work.step()?;
            let id = u16_at(row, 2 + i * 2)?;
            let serial = if i == 0 {
                original.serial
            } else {
                self.allocate()
            };
            glyphs.push(Glyph {
                id,
                serial,
                ..original
            });
        }
        self.items.splice(at..at + 1, glyphs);
        Some(at + count)
    }

    fn alternate(&mut self, data: &[u8], at: usize) -> Option<usize> {
        let variants = self.sequence(data, at)?;
        if u16_at(variants, 0)? == 0 {
            return None;
        }
        self.set(at, u16_at(variants, 2)?);
        Some(at + 1)
    }

    fn set(&mut self, at: usize, id: u16) {
        self.items[at].id = id;
        self.mutated = true;
    }

    fn ligature(&mut self, data: &[u8], at: usize, filter: Filter<'_>) -> Option<usize> {
        let options = self.sequence(data, at)?;
        let size = usize::from(u16_at(options, 0)?);
        let mut pos_buf = [0usize; MAX_CONTEXT];
        for row in 0..size {
            self.work.step()?;
            let mut rest_len = 0usize;
            let Some(id) =
                self.match_ligature(options, row, at, filter, &mut pos_buf, &mut rest_len)
            else {
                continue;
            };
            let total = rest_len + 1;
            let mut positions = [0usize; MAX_CONTEXT + 1];
            positions[0] = at;
            positions[1..total].copy_from_slice(&pos_buf[..rest_len]);
            let positions = &positions[..total];
            let group = self.allocate();
            // In-place deletion also moves the tail of the buffer.
            self.work.spend(
                positions[1..]
                    .iter()
                    .map(|&index| (self.items.len() - index).div_ceil(128))
                    .sum(),
            )?;
            let final_point = *positions.last()?;
            let final_cluster = self.items[final_point].scalar.cluster;
            let cluster = self.items[at..=final_point]
                .iter()
                .map(|glyph| glyph.scalar.cluster)
                .min()?;
            let mut components = 0u16;
            let mut last = at;
            for &index in positions {
                for glyph in &mut self.items[last..index] {
                    glyph.scalar.cluster = cluster;
                    if glyph.mark() {
                        glyph.ligature = group;
                        glyph.component = components;
                    }
                }
                components = components.saturating_add(self.items[index].components);
                last = index + 1;
            }
            let mut end = final_point + 1;
            while let Some(mark) = self.items.get_mut(end).filter(|glyph| glyph.mark()) {
                self.work.step()?;
                if mark.scalar.cluster == final_cluster {
                    mark.scalar.cluster = cluster;
                }
                mark.ligature = group;
                mark.component = components;
                end += 1;
            }
            let all_marks = positions.iter().all(|&index| self.items[index].mark());
            let first = &mut self.items[at];
            first.scalar.cluster = cluster;
            first.id = id;
            first.ligature = group;
            first.components = components;
            first.ligated = !all_marks;
            for &remove in positions[1..].iter().rev() {
                self.items.remove(remove);
            }
            self.mutated = true;
            return Some(final_point + 2 - positions.len());
        }
        None
    }

    fn match_ligature(
        &mut self,
        options: &[u8],
        row: usize,
        at: usize,
        filter: Filter<'_>,
        pos_buf: &mut [usize; MAX_CONTEXT],
        pos_len: &mut usize,
    ) -> Option<u16> {
        let lig = offset(options, 2 + row * 2)?;
        let id = u16_at(lig, 0)?;
        let size = u16_at(lig, 2)?.checked_sub(1)? as usize;
        if size > MAX_CONTEXT {
            return None;
        }
        let (components, _) = lig.get(4..4 + 2 * size)?.as_chunks::<2>();
        let atoms = components
            .iter()
            .map(|&pair| Some(Atom::Glyph(u16::from_be_bytes(pair))));
        filter.match_sequence_into(
            self.items,
            at,
            1,
            atoms,
            true,
            self.work,
            Some((pos_buf, pos_len)),
        )?;
        Some(id)
    }

    fn context(
        &mut self,
        data: &[u8],
        chain: bool,
        at: usize,
        filter: Filter<'_>,
        depth: usize,
    ) -> Option<usize> {
        let matched = contextual(data, chain, self.items, at, filter, self.work)?;
        let input = matched.input();
        let end = *input.last()? + 1;
        let after = self.items.get(end).map(|glyph| glyph.serial);
        let remaining = self.items.len().checked_sub(end)?;
        let mut actions = [(0u32, 0u16); MAX_CONTEXT];
        let mut action_len = 0usize;
        for (idx, lookup) in matched.actions() {
            if let Some(&pos) = input.get(idx)
                && action_len < MAX_CONTEXT
            {
                actions[action_len] = (self.items[pos].serial, lookup);
                action_len += 1;
            }
        }
        for &(serial, lookup) in &actions[..action_len] {
            if let Some(index) = self.find(at, serial)
                && depth + 1 < MAX_LOOKUP_DEPTH
                && let Some(nested) = self.layout.lookup(lookup)
            {
                let prepared = PreparedLookup::new(nested, self.defs, self.gdef_classes, None);
                if prepared.accepts(&self.items[index], self.work) {
                    self.apply_at(&prepared, index, depth + 1);
                }
            }
        }
        let Some(serial) = after else {
            return Some(self.items.len());
        };
        // A nested ligature may take the next glyph as well. The glyphs behind
        // it still have their turn.
        Some(
            self.find(at, serial)
                .unwrap_or_else(|| self.items.len().saturating_sub(remaining).max(at)),
        )
    }

    fn find(&mut self, start: usize, serial: u32) -> Option<usize> {
        for index in start..self.items.len() {
            self.work.step()?;
            if self.items[index].serial == serial {
                return Some(index);
            }
        }
        None
    }

    fn reverse(&mut self, data: &[u8], at: usize, filter: Filter<'_>) -> Option<usize> {
        if u16_at(data, 0)? != 1 {
            return None;
        }
        let covered = coverage(data, 2)?.index(self.items[at].id())?;
        let before_count = usize::from(u16_at(data, 4)?);
        if before_count > MAX_CONTEXT {
            return None;
        }
        let before_at = 6usize;
        let after_count_at = before_at.checked_add(before_count * 2)?;
        let after_count = usize::from(u16_at(data, after_count_at)?);
        if after_count > MAX_CONTEXT {
            return None;
        }
        let after_at = after_count_at + 2;
        let subst_count_at = after_at.checked_add(after_count * 2)?;
        let count = u16_at(data, subst_count_at)?;
        if covered >= count {
            return None;
        }
        let replacement = u16_at(data, subst_count_at + 2 + usize::from(covered) * 2)?;
        let before = (0..before_count).map(|i| {
            let cov = coverage(data, before_at + i * 2)?;
            Some(Atom::Covered(cov))
        });
        let after = (0..after_count).map(|i| {
            let cov = coverage(data, after_at + i * 2)?;
            Some(Atom::Covered(cov))
        });
        filter.match_sequence_into(self.items, at, -1, before, false, self.work, None)?;
        filter.match_sequence_into(self.items, at, 1, after, false, self.work, None)?;
        self.set(at, replacement);
        Some(at + 1)
    }

    fn allocate(&mut self) -> u32 {
        let value = self.serial;
        self.serial = self.serial.wrapping_add(1);
        value
    }
}
