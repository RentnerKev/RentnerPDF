use std::cell::Cell;

use crate::fonts::sfnt::layout::{ClassDefinition, Coverage, GlyphDefinitions, Lookup};

use super::{Glyph, MAX_CONTEXT, Work, offset, u16_at};

// A plan belongs to a single font, location and thread. Cache only the
// decision for the first glyph, never the result of a contextual match.
#[derive(Clone, Copy)]
enum Start {
    Filtered,
    Uncovered,
    Possible,
}

pub(super) struct StartCache([Cell<Option<Start>>; 128]);

impl Default for StartCache {
    fn default() -> Self {
        Self([const { Cell::new(None) }; 128])
    }
}

pub(super) struct PreparedLookup<'a, 'p> {
    pub(super) lookup: Lookup<'a>,
    pub(super) filter: Filter<'a>,
    cache: Option<&'p StartCache>,
}

impl<'a, 'p> PreparedLookup<'a, 'p> {
    pub(super) fn new(
        lookup: Lookup<'a>,
        defs: Option<GlyphDefinitions<'a>>,
        cache: Option<&'p StartCache>,
    ) -> Self {
        let filter = Filter::new(lookup, defs);
        // Without GDEF the same glyph ID may be a mark or a ligature
        // depending on its source. Bound the extra probes on a cold miss.
        let cache = cache.filter(|_| filter.has_stable_classes() && lookup.subtable_count() <= 4);
        Self {
            lookup,
            filter,
            cache,
        }
    }

    #[inline(always)]
    pub(super) fn accepts(&self, glyph: &Glyph, work: &mut Work) -> bool {
        let Some(slot) = self.cache.and_then(|c| c.0.get(usize::from(glyph.id))) else {
            return !self.filter.skips(*glyph);
        };
        let start = slot.get().unwrap_or_else(|| {
            let result = self.classify(*glyph);
            slot.set(Some(result));
            result
        });
        match start {
            Start::Filtered => false,
            Start::Uncovered => {
                // Charge the same subtable visits as the uncached path.
                let _ = work.spend(self.lookup.subtable_count());
                false
            }
            Start::Possible => true,
        }
    }

    #[cold]
    fn classify(&self, glyph: Glyph) -> Start {
        if self.filter.skips(glyph) {
            Start::Filtered
        } else if self.covers(glyph) {
            Start::Possible
        } else {
            Start::Uncovered
        }
    }

    fn covers(&self, glyph: Glyph) -> bool {
        (0..self.lookup.subtable_count()).any(|sub| {
            let Some((op, data)) = self.lookup.subtable(sub as u16) else {
                return false;
            };
            // Context and chained context (GSUB 5/6 and GPOS 7/8) format
            // three carry a sequence of coverages. Defer to the full match.
            if matches!(op, 5..=8) && u16_at(data, 0) == Some(3) {
                return true;
            }
            coverage(data, 2).is_some_and(|table| table.index(glyph.id()).is_some())
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Filter<'a> {
    classes: Option<ClassDefinition<'a>>,
    attachments: Option<ClassDefinition<'a>>,
    marks: Option<Coverage<'a>>,
    pub(super) flags: u16,
}

impl<'a> Filter<'a> {
    pub(super) fn new(lookup: Lookup<'a>, defs: Option<GlyphDefinitions<'a>>) -> Self {
        Self {
            classes: defs.and_then(GlyphDefinitions::glyph_classes),
            attachments: defs.and_then(GlyphDefinitions::mark_attachment_classes),
            marks: lookup
                .mark_filtering_set()
                .and_then(|index| defs?.mark_filtering_set(index)),
            flags: lookup.flags(),
        }
    }

    pub(super) fn class(self, glyph: Glyph) -> u16 {
        if let Some(classes) = self.classes {
            classes.class(glyph.id())
        } else if glyph.ligated {
            2
        } else if glyph.mark() {
            3
        } else {
            1
        }
    }

    fn has_exclusions(self) -> bool {
        self.flags & 0xFF1E != 0
    }

    pub(super) fn has_stable_classes(self) -> bool {
        self.classes.is_some() || !self.has_exclusions()
    }

    pub(super) fn skips(self, glyph: Glyph) -> bool {
        if !self.has_exclusions() {
            return false;
        }
        match self.class(glyph) {
            1 => self.flags & 2 != 0,
            2 => self.flags & 4 != 0,
            3 if self.flags & 8 != 0 => true,
            3 if self.flags & 0x10 != 0 => self
                .marks
                .is_none_or(|marks| marks.index(glyph.id()).is_none()),
            3 if self.flags & 0xFF00 != 0 => {
                self.attachments.map_or(0, |table| table.class(glyph.id())) != self.flags >> 8
            }
            _ => false,
        }
    }

    pub(super) fn next(
        self,
        items: &[Glyph],
        mut from: usize,
        delta: isize,
        work: &mut Work,
    ) -> Option<usize> {
        loop {
            from = from.checked_add_signed(delta)?;
            let glyph = *items.get(from)?;
            work.step()?;
            if !self.skips(glyph)
                && (glyph.ligated || !super::unicode::is_default_ignorable(glyph.scalar.ch))
            {
                return Some(from);
            }
        }
    }

    pub(super) fn match_sequence<'t>(
        self,
        items: &[Glyph],
        mut from: usize,
        delta: isize,
        atoms: impl IntoIterator<Item = Atom<'t>>,
        same_syllable: bool,
        work: &mut Work,
    ) -> Option<Vec<usize>> {
        // Most ligature candidates fail on the first component.
        let mut positions = Vec::new();
        let syllable = items[from].scalar.syllable;
        for atom in atoms {
            loop {
                from = from.checked_add_signed(delta)?;
                let glyph = *items.get(from)?;
                work.step()?;
                if same_syllable && syllable != 0 && glyph.scalar.syllable != syllable {
                    return None;
                }
                if self.skips(glyph) {
                    continue;
                }
                if atom.matches(glyph) {
                    positions.push(from);
                    break;
                }
                if glyph.ligated
                    || glyph.scalar.ch == '\u{200C}'
                    || !super::unicode::is_default_ignorable(glyph.scalar.ch)
                {
                    return None;
                }
            }
        }
        Some(positions)
    }
}

#[derive(Clone, Copy)]
pub(super) enum Atom<'a> {
    Glyph(u16),
    Class(ClassDefinition<'a>, u16),
    Covered(Coverage<'a>),
}

impl Atom<'_> {
    fn matches(self, glyph: Glyph) -> bool {
        match self {
            Self::Glyph(id) => glyph.id == id,
            Self::Class(table, class) => table.class(glyph.id()) == class,
            Self::Covered(table) => table.index(glyph.id()).is_some(),
        }
    }
}

pub(super) fn coverage(data: &[u8], at: usize) -> Option<Coverage<'_>> {
    Coverage::read(offset(data, at)?).ok()
}

fn class(data: &[u8], at: usize) -> Option<ClassDefinition<'_>> {
    ClassDefinition::read(offset(data, at)?).ok()
}

pub(super) struct Match {
    pub(super) input: Vec<usize>,
    pub(super) actions: Vec<(usize, u16)>,
}

pub(super) fn contextual(
    data: &[u8],
    chain: bool,
    items: &[Glyph],
    index: usize,
    filter: Filter<'_>,
    work: &mut Work,
) -> Option<Match> {
    let format = u16_at(data, 0)?;
    let rule = Scan {
        items,
        index,
        filter,
        chain,
    };
    if format == 3 {
        return rule.format_three(data, work);
    }
    let glyph = items.get(index)?.id();
    let covered = coverage(data, 2)?.index(glyph)?;
    let (at, row, classes) = match (format, chain) {
        (1, _) => (4, covered, None),
        (2, false) => {
            let input = class(data, 4)?;
            (6, input.class(glyph), Some([input; 3]))
        }
        (2, true) => {
            let input = class(data, 6)?;
            (
                10,
                input.class(glyph),
                Some([class(data, 4)?, input, class(data, 8)?]),
            )
        }
        _ => return None,
    };
    if row >= u16_at(data, at)? {
        return None;
    }
    let rules = offset(data, at + 2 + usize::from(row) * 2)?;
    let count = u16_at(rules, 0)?;
    for item in 0..usize::from(count) {
        work.step()?;
        let Some(data) = offset(rules, 2 + item * 2) else {
            continue;
        };
        if let Some(result) = rule.segment_rule(data, classes, work) {
            return Some(result);
        }
    }
    None
}

struct Scan<'a, 'g> {
    items: &'g [Glyph],
    index: usize,
    filter: Filter<'a>,
    chain: bool,
}

impl Scan<'_, '_> {
    fn format_three(&self, data: &[u8], work: &mut Work) -> Option<Match> {
        let mut list = Reader::new(data, 2);
        let covered = |at| Some(Atom::Covered(coverage(data, at)?));
        if self.chain {
            let before = list.atoms(0, covered)?;
            let input = list.atoms(0, covered)?;
            let after = list.atoms(0, covered)?;
            let count = list.word()?;
            self.matches(before, input, after, list.actions(count)?, true, work)
        } else {
            let size = list.word()?;
            let count = list.word()?;
            let input = list.known_atoms(size, covered)?;
            self.matches(
                Vec::new(),
                input,
                Vec::new(),
                list.actions(count)?,
                true,
                work,
            )
        }
    }

    fn segment_rule(
        &self,
        data: &[u8],
        classes: Option<[ClassDefinition<'_>; 3]>,
        work: &mut Work,
    ) -> Option<Match> {
        let mut list = Reader::new(data, 0);
        let atoms = |which: usize| {
            move |at| {
                let value = u16_at(data, at)?;
                Some(if let Some(classes) = classes {
                    Atom::Class(classes[which], value)
                } else {
                    Atom::Glyph(value)
                })
            }
        };
        if self.chain {
            let before = list.atoms(0, atoms(0))?;
            let input = list.atoms(1, atoms(1))?;
            let after = list.atoms(0, atoms(2))?;
            let count = list.word()?;
            self.matches(before, input, after, list.actions(count)?, false, work)
        } else {
            let size = list.word()?.checked_sub(1)?;
            let count = list.word()?;
            let input = list.known_atoms(size, atoms(1))?;
            self.matches(
                Vec::new(),
                input,
                Vec::new(),
                list.actions(count)?,
                false,
                work,
            )
        }
    }

    fn matches(
        &self,
        before: Vec<Atom<'_>>,
        mut input: Vec<Atom<'_>>,
        after: Vec<Atom<'_>>,
        actions: Vec<(usize, u16)>,
        includes_first: bool,
        work: &mut Work,
    ) -> Option<Match> {
        if includes_first {
            if !input.first()?.matches(self.items[self.index]) {
                return None;
            }
            input.remove(0);
        }
        let mut positions = Vec::with_capacity(input.len() + 1);
        positions.push(self.index);
        positions.extend(
            self.filter
                .match_sequence(self.items, self.index, 1, input, true, work)?,
        );
        self.filter
            .match_sequence(self.items, self.index, -1, before, false, work)?;
        self.filter
            .match_sequence(self.items, *positions.last()?, 1, after, false, work)?;
        Some(Match {
            input: positions,
            actions,
        })
    }
}

pub(super) struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(super) fn new(data: &'a [u8], at: usize) -> Self {
        Self { data, at }
    }

    pub(super) fn word(&mut self) -> Option<u16> {
        let value = u16_at(self.data, self.at)?;
        self.at += 2;
        Some(value)
    }

    pub(super) fn atoms<'s>(
        &mut self,
        exclude: u16,
        read: impl FnMut(usize) -> Option<Atom<'s>>,
    ) -> Option<Vec<Atom<'s>>> {
        let count = self.word()?.checked_sub(exclude)?;
        self.known_atoms(count, read)
    }

    fn known_atoms<'s>(
        &mut self,
        count: u16,
        mut read: impl FnMut(usize) -> Option<Atom<'s>>,
    ) -> Option<Vec<Atom<'s>>> {
        let count = usize::from(count);
        if count > MAX_CONTEXT {
            return None;
        }
        let mut atoms = Vec::with_capacity(count);
        for _ in 0..count {
            atoms.push(read(self.at)?);
            self.at += 2;
        }
        Some(atoms)
    }

    fn actions(&mut self, count: u16) -> Option<Vec<(usize, u16)>> {
        let count = usize::from(count);
        if count > MAX_CONTEXT {
            return None;
        }
        let mut actions = Vec::with_capacity(count);
        for _ in 0..count {
            actions.push((usize::from(self.word()?), self.word()?));
        }
        Some(actions)
    }
}
