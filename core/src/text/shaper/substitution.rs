use crate::fonts::sfnt::layout::{GlyphDefinitions, Layout};

use super::accel::GlyphDigest;
use super::matching::{
    Atom, BASE, Classes, Filter, LIGATURE, MARK, PreparedLookup, Syllables, contextual, coverage,
};
use super::scripts::{
    DOTTED_CIRCLE, Role, Scalar, ScriptKind, find_universal_syllables, flags, reposition_reph,
    role,
};
use super::{Glyph, LookupStep, MAX_CONTEXT, MAX_LOOKUP_DEPTH, Work, offset, u16_at};

#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    layout: Layout<'_>,
    defs: Option<GlyphDefinitions<'_>>,
    classes: Classes<'_>,
    items: &mut Vec<Glyph>,
    run_digest: &mut GlyphDigest,
    work: &mut Work,
    steps: &[LookupStep],
    kind: ScriptKind,
    universal: Universal<'_>,
) -> Option<bool> {
    let count = items.len();
    let mut buffer = Buffer {
        layout,
        defs,
        classes,
        items,
        work,
        ligatures: 0,
        limit: count.saturating_mul(16).saturating_add(32).min(1 << 20),
        mutated: false,
        forms: 0,
        joiners: false,
        syllables: Syllables::Input,
        alternates: true,
    };
    let mut reordered = false;
    let mut any_mutated = false;
    let mut stage = 0;
    // Whether lookups before the syllables of the Universal Shaping Engine
    // changed glyphs.
    let mut early = false;
    for step in steps {
        if kind == ScriptKind::Universal {
            if early && step.stage >= SYLLABLES {
                resegment(buffer.items, buffer.work, universal.script)?;
                early = false;
            }
            if pause_universal(buffer.items, buffer.work, stage, step.stage, universal)? {
                any_mutated = true;
                universal.add_dotted_circle(run_digest);
            }
            stage = step.stage;
        } else if !reordered
            && step.stage >= 10
            && matches!(
                kind,
                ScriptKind::Indic | ScriptKind::Myanmar | ScriptKind::Khmer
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
        let mut prepared = PreparedLookup::new(lookup, defs, classes, compiled);
        buffer.forms = step.forms;
        buffer.joiners = step.joiners;
        buffer.alternates = step.alternates;
        if kind == ScriptKind::Universal {
            buffer.syllables = if step.syllables {
                Syllables::All
            } else {
                Syllables::Off
            };
        }
        prepared.filter.syllables = buffer.syllables;
        let reverse = compiled.map_or_else(
            || lookup.lookup_type() == 8 || lookup.subtable(0).is_some_and(|(op, _)| op == 8),
            |c| c.reverse,
        );
        buffer.mutated = false;
        if reverse {
            for i in (0..buffer.items.len()).rev() {
                buffer.work.step()?;
                if (step.forms == 0 || step.forms & buffer.items[i].scalar.forms() != 0)
                    && prepared.accepts(&buffer.items[i], buffer.work)
                {
                    buffer.apply_at(&prepared, i, 0);
                }
            }
        } else {
            let mut i = 0;
            while i < buffer.items.len() {
                buffer.work.step()?;
                if (step.forms == 0 || step.forms & buffer.items[i].scalar.forms() != 0)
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
            early |= step.stage < SYLLABLES;
            let mut digest = GlyphDigest::EMPTY;
            for glyph in buffer.items.iter() {
                digest.add(glyph.id);
            }
            *run_digest = digest;
        }
    }
    if kind == ScriptKind::Universal {
        if early {
            resegment(buffer.items, buffer.work, universal.script)?;
        }
        if pause_universal(buffer.items, buffer.work, stage, u8::MAX, universal)? {
            any_mutated = true;
            universal.add_dotted_circle(run_digest);
        }
    } else if !reordered
        && matches!(
            kind,
            ScriptKind::Indic | ScriptKind::Myanmar | ScriptKind::Khmer
        )
    {
        reposition_reph(buffer.items);
    }
    Some(any_mutated)
}

/// What the Universal Shaping Engine needs to know about a run.
#[derive(Clone, Copy)]
pub(super) struct Universal<'a> {
    /// The script of the run.
    pub(super) script: &'a [u8; 4],
    /// See [`super::features::Plan::repha`].
    pub(super) repha: bool,
    /// The glyph of the font for the dotted circle, which stands for the
    /// missing base of a broken syllable.
    pub(super) dotted_circle: Option<u16>,
}

impl Universal<'_> {
    /// Adds the dotted circle to `digest`, after it went into the text.
    pub(super) fn add_dotted_circle(self, digest: &mut GlyphDigest) {
        if let Some(circle) = self.dotted_circle {
            digest.add(circle);
        }
    }
}

/// The stage of [`super::features`] from which the Universal Shaping Engine
/// works on syllables.
const SYLLABLES: u8 = 2;

/// Finds the syllables of the Universal Shaping Engine in `items` again.
fn resegment(items: &mut [Glyph], work: &mut Work, script: &[u8; 4]) -> Option<()> {
    work.spend(items.len())?;
    let mut scalars: Vec<Scalar> = items.iter().map(|glyph| glyph.scalar).collect();
    find_universal_syllables(&mut scalars, script);
    for (glyph, scalar) in items.iter_mut().zip(scalars) {
        glyph.scalar = scalar;
    }
    Some(())
}

/// Does what the Universal Shaping Engine does between the stages `from` and
/// `to` of [`super::features`], and returns whether it added dotted circles.
pub(super) fn pause_universal(
    items: &mut Vec<Glyph>,
    work: &mut Work,
    from: u8,
    to: u8,
    universal: Universal<'_>,
) -> Option<bool> {
    const RPHF: u8 = 3;
    const PREF: u8 = 4;
    const BASIC: u8 = 5;
    const TOPOGRAPHICAL: u8 = 10;
    let crosses = |stage: u8| from < stage && stage <= to;
    let clear = |items: &mut [Glyph]| {
        for glyph in items {
            glyph.scalar.flags &= !flags::SUBSTITUTED;
        }
    };
    if crosses(RPHF) {
        work.spend(items.len())?;
        clear(items);
    }
    if crosses(PREF) {
        work.spend(items.len())?;
        if universal.repha {
            // The first glyph that `rphf` replaced at the start of a syllable
            // becomes a repha.
            for_each_syllable(items, |syllable| {
                for glyph in syllable {
                    if glyph.scalar.flags & flags::REPH_RANGE == 0 {
                        break;
                    }
                    if glyph.scalar.flags & flags::SUBSTITUTED != 0 {
                        glyph.scalar.flags |= flags::REPHA;
                        break;
                    }
                }
            });
        }
        clear(items);
    }
    if crosses(BASIC) {
        // The first glyph of a syllable that `pref` replaced goes before the
        // base, like a vowel sign written there.
        work.spend(items.len())?;
        for_each_syllable(items, |syllable| {
            if let Some(glyph) = syllable
                .iter_mut()
                .find(|glyph| glyph.scalar.flags & flags::SUBSTITUTED != 0)
            {
                glyph.scalar.flags |= flags::PRE_BASE;
            }
        });
    }
    let mut inserted = false;
    if crosses(TOPOGRAPHICAL) {
        if let Some(circle) = universal.dotted_circle {
            inserted = insert_dotted_circles(items, work, circle)?;
        }
        let mut start = 0;
        while start < items.len() {
            let syllable = items[start].scalar.syllable;
            let end = items[start..]
                .iter()
                .position(|glyph| glyph.scalar.syllable != syllable)
                .map_or(items.len(), |length| start + length);
            work.spend(end - start)?;
            if items[start].scalar.flags & flags::REORDERED != 0 {
                reorder_syllable(items, work, start, end)?;
            }
            start = end;
        }
        // The features after this apply across syllables.
        for glyph in items.iter_mut() {
            glyph.scalar.syllable = 0;
        }
    }
    Some(inserted)
}

/// Writes the glyph `circle` for the missing base of each broken syllable,
/// and returns whether there was one.
///
/// Like in HarfRust, the circle goes before the first glyph of the syllable,
/// behind a repha that starts it. It belongs to the cluster of the first
/// glyph and takes its form, but has no class.
fn insert_dotted_circles(items: &mut Vec<Glyph>, work: &mut Work, circle: u16) -> Option<bool> {
    if items
        .iter()
        .all(|glyph| glyph.scalar.flags & flags::BROKEN == 0)
    {
        return Some(false);
    }
    work.spend(items.len())?;
    let mut output = Vec::with_capacity(items.len() + 1);
    let mut start = 0;
    while let Some(&first) = items.get(start) {
        let end = items[start..]
            .iter()
            .position(|glyph| glyph.scalar.syllable != first.scalar.syllable)
            .map_or(items.len(), |length| start + length);
        if first.scalar.flags & flags::BROKEN != 0 {
            let base = start
                + items[start..end]
                    .iter()
                    .take_while(|glyph| current_role(glyph) == Role::Repha)
                    .count();
            output.extend_from_slice(&items[start..base]);
            output.push(Glyph::new(
                circle,
                Scalar {
                    ch: DOTTED_CIRCLE,
                    flags: (first.scalar.flags & (flags::REORDERED | flags::BROKEN))
                        | flags::UNCLASSIFIED,
                    ..first.scalar
                },
            ));
            output.extend_from_slice(&items[base..end]);
        } else {
            output.extend_from_slice(&items[start..end]);
        }
        start = end;
    }
    *items = output;
    Some(true)
}

fn for_each_syllable(items: &mut [Glyph], mut action: impl FnMut(&mut [Glyph])) {
    let mut rest = items;
    while let Some(first) = rest.first() {
        let syllable = first.scalar.syllable;
        let end = rest
            .iter()
            .position(|glyph| glyph.scalar.syllable != syllable)
            .unwrap_or(rest.len());
        let (current, next) = rest.split_at_mut(end);
        action(current);
        rest = next;
    }
}

/// The role of a glyph, which the stages of `rphf` and `pref` can change.
fn current_role(glyph: &Glyph) -> Role {
    if glyph.scalar.flags & flags::PRE_BASE != 0 {
        Role::PreBase
    } else if glyph.scalar.flags & flags::REPHA != 0 {
        Role::Repha
    } else {
        role(glyph.scalar.ch)
    }
}

fn is_halant(glyph: &Glyph) -> bool {
    // The sakot of Tai Tham joins consonants, but vowel signs move over it.
    current_role(glyph) == Role::Halant && glyph.scalar.ch != '\u{1A60}' && !glyph.ligated
}

/// Moves a repha behind the base and pre-base glyphs before it, as the
/// specification of the Universal Shaping Engine says.
fn reorder_syllable(items: &mut [Glyph], work: &mut Work, start: usize, end: usize) -> Option<()> {
    if current_role(&items[start]) == Role::Repha && end - start > 1 {
        // Before the first glyph after the base, or at the end.
        for at in start + 1..end {
            let after_base = matches!(current_role(&items[at]), Role::PreBase | Role::PostBase)
                || is_halant(&items[at]);
            if after_base || at == end - 1 {
                let last = if after_base { at - 1 } else { at };
                merge_clusters(items, work, start, last + 1)?;
                items[start..=last].rotate_left(1);
                break;
            }
        }
    }
    // After the last halant before them, or at the start. Only the first
    // glyph of a multiple substitution moves.
    let mut first = start;
    for at in start..end {
        let glyph = items[at];
        if is_halant(&glyph) {
            first = at + 1;
        } else if current_role(&glyph) == Role::PreBase && glyph.component == 0 && first < at {
            merge_clusters(items, work, first, at + 1)?;
            items[first..=at].rotate_right(1);
        }
    }
    Some(())
}

/// Gives the glyphs from `start` to `end` one cluster, and with them those
/// outside that share a cluster with the first or the last one.
fn merge_clusters(
    items: &mut [Glyph],
    work: &mut Work,
    mut start: usize,
    mut end: usize,
) -> Option<()> {
    let cluster = |glyph: &Glyph| glyph.scalar.cluster;
    let (first, last) = (cluster(&items[start]), cluster(&items[end - 1]));
    let merged = items[start..end].iter().map(cluster).min()?;
    while last != merged && items.get(end).map(cluster) == Some(last) {
        end += 1;
    }
    while first != merged && start > 0 && cluster(&items[start - 1]) == first {
        start -= 1;
    }
    work.spend(end - start)?;
    for glyph in &mut items[start..end] {
        glyph.scalar.cluster = merged;
    }
    Some(())
}

struct Buffer<'a, 'g> {
    layout: Layout<'a>,
    defs: Option<GlyphDefinitions<'a>>,
    classes: Classes<'a>,
    items: &'g mut Vec<Glyph>,
    work: &'g mut Work,
    /// The number of the last ligature.
    ligatures: u32,
    limit: usize,
    mutated: bool,
    /// What the lookups of the current step need of the glyphs.
    forms: u16,
    joiners: bool,
    syllables: Syllables,
    alternates: bool,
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
            self.keep_cluster(at)?;
            self.items.remove(at);
            return Some(at);
        }
        let mut glyphs = Vec::with_capacity(count);
        for i in 0..count {
            self.work.step()?;
            let mut glyph = Glyph {
                id: u16_at(row, 2 + i * 2)?,
                multiplied: true,
                ..original
            };
            glyph.scalar.flags |= flags::SUBSTITUTED;
            glyph.scalar.flags &= !self.classified();
            if original.class == LIGATURE {
                glyph.class = BASE;
            }
            // Glyphs of a ligature keep their place there.
            if original.ligature == 0 {
                glyph.component = i as u16;
            }
            glyphs.push(glyph);
        }
        self.items.splice(at..at + 1, glyphs);
        Some(at + count)
    }

    /// Leaves the text of the glyph at `at`, which is about to go, to the
    /// glyph before it, or to the next one at the start.
    fn keep_cluster(&mut self, at: usize) -> Option<()> {
        let cluster = |glyph: &Glyph| glyph.scalar.cluster;
        let own = cluster(&self.items[at]);
        let before = at.checked_sub(1).map(|index| cluster(&self.items[index]));
        let after = self.items.get(at + 1).map(cluster);
        if before == Some(own) || after == Some(own) {
            return Some(());
        }
        let Some(before) = before else {
            return after.map_or(Some(()), |_| self.merge_clusters(at, at + 2));
        };
        if own < before {
            for glyph in self.items[..at].iter_mut().rev() {
                self.work.step()?;
                if glyph.scalar.cluster != before {
                    break;
                }
                glyph.scalar.cluster = own;
            }
        }
        Some(())
    }

    fn merge_clusters(&mut self, start: usize, end: usize) -> Option<()> {
        merge_clusters(self.items, self.work, start, end)
    }

    fn alternate(&mut self, data: &[u8], at: usize) -> Option<usize> {
        let variants = self.sequence(data, at)?;
        if !self.alternates || u16_at(variants, 0)? == 0 {
            return None;
        }
        self.set(at, u16_at(variants, 2)?);
        Some(at + 1)
    }

    fn set(&mut self, at: usize, id: u16) {
        let classified = self.classified();
        let glyph = &mut self.items[at];
        glyph.id = id;
        glyph.scalar.flags |= flags::SUBSTITUTED;
        glyph.scalar.flags &= !classified;
        self.mutated = true;
    }

    /// The flag that a substitution clears, because the new glyph gets a
    /// class: like in HarfRust, the class of `GDEF`, or none without one.
    fn classified(&self) -> u8 {
        if self.classes.are_missing() {
            0
        } else {
            flags::UNCLASSIFIED
        }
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
            let rest = &pos_buf[..rest_len];
            let Some(&last) = rest.last() else {
                // A ligature of one glyph is like a single substitution.
                self.set(at, id);
                return Some(at + 1);
            };
            self.ligate(at, rest, id)?;
            return Some(last + 1 - rest_len);
        }
        None
    }

    /// Replaces the glyph at `at` and those at `rest` by the ligature `id`.
    ///
    /// The marks between the components and behind them remember to which
    /// component they belong, also when ligatures become part of others. The
    /// components are counted in full, where HarfRust has four bits for them
    /// and three for the number of the ligature.
    fn ligate(&mut self, at: usize, rest: &[usize], id: u16) -> Option<()> {
        // In-place deletion also moves the tail of the buffer.
        self.work.spend(
            rest.iter()
                .map(|&index| (self.items.len() - index).div_ceil(128))
                .sum(),
        )?;
        let end = rest.last()? + 1;
        self.merge_clusters(at, end)?;
        let class = self.classes.of(self.items[at]);
        let only_marks_follow = rest
            .iter()
            .all(|&index| self.classes.of(self.items[index]) == MARK);
        // A letter with marks stays a letter for further marks, and marks stay
        // a mark, which keeps its place on an earlier ligature.
        let letters = !(only_marks_follow && matches!(class, BASE | MARK));
        let ligature = if letters { self.allocate() } else { 0 };
        let mut part = self.items[at];
        // The components of the last part, and of all parts up to it.
        let mut own = part.component_count(class);
        let mut total = own;
        let mut between = at + 1;
        for &index in rest {
            if letters {
                for glyph in &mut self.items[between..index] {
                    glyph.attach(ligature, total, own);
                }
            }
            part = self.items[index];
            own = if part.multiplied && part.component != 0 {
                // All glyphs of a multiple substitution are one component.
                0
            } else {
                part.component_count(self.classes.of(part))
            };
            total = total.saturating_add(own);
            between = index + 1;
        }
        if part.ligature != 0 && !(only_marks_follow && class == MARK) {
            for glyph in &mut self.items[end..] {
                self.work.step()?;
                if glyph.ligature != part.ligature || glyph.component == 0 {
                    break;
                }
                glyph.attach(ligature, total, own);
            }
        }
        let first = &mut self.items[at];
        first.id = id;
        first.scalar.flags |= flags::SUBSTITUTED;
        // HarfRust gives a ligature its class also where `GDEF` has none.
        first.scalar.flags &= !flags::UNCLASSIFIED;
        first.ligated = true;
        first.multiplied = false;
        if letters {
            first.class = LIGATURE;
            first.ligature = ligature;
            first.component = 0;
            first.components = total;
        }
        for &index in rest.iter().rev() {
            self.items.remove(index);
        }
        self.mutated = true;
        Some(())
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
        filter
            .for_input(self.forms, self.joiners)
            .match_sequence_into(
                self.items,
                at,
                1,
                atoms,
                true,
                self.work,
                Some((&mut *pos_buf, &mut *pos_len)),
            )?;
        filter
            .may_join(self.items, at, &pos_buf[..*pos_len], self.work)
            .then_some(id)
    }

    fn context(
        &mut self,
        data: &[u8],
        chain: bool,
        at: usize,
        filter: Filter<'_>,
        depth: usize,
    ) -> Option<usize> {
        let filter = filter.for_input(self.forms, self.joiners);
        let mut matched = contextual(data, chain, self.items, at, filter, self.work)?;
        for (place, lookup) in matched.actions() {
            self.work.step()?;
            if depth + 1 < MAX_LOOKUP_DEPTH
                && let Some(&index) = matched.input().get(place)
                && index < self.items.len()
                && let Some(nested) = self.layout.lookup(lookup)
            {
                // The flags of the nested lookup are about the glyphs around
                // this one. The action has chosen the glyph itself, even if
                // the lookup would skip it elsewhere.
                let mut prepared = PreparedLookup::new(nested, self.defs, self.classes, None);
                prepared.filter.syllables = self.syllables;
                let count = self.items.len();
                self.apply_at(&prepared, index, depth + 1);
                let change = self.items.len() as isize - count as isize;
                if change != 0 && matched.resize(place, change).is_none() {
                    break;
                }
            }
        }
        Some(matched.end())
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
        self.ligatures += 1;
        self.ligatures
    }
}
