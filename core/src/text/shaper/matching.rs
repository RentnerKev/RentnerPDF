use crate::fonts::sfnt::layout::{ClassDefinition, Coverage, GlyphDefinitions, Lookup};

use super::accel::CompiledLookup;
use super::scripts::{flags, is_ignorable};
use super::{Glyph, MAX_CONTEXT, Work, offset, u16_at, unicode};

pub(super) const BASE: u16 = 1;
pub(super) const LIGATURE: u16 = 2;
pub(super) const MARK: u16 = 3;
/// The lookup flag for skipping marks.
pub(super) const IGNORE_MARKS: u16 = 8;
/// The lookup flags for skipping whole glyph classes.
pub(super) const IGNORE_CLASSES: u16 = 0xE;

/// The classes of the glyphs: those of `GDEF`, or else what their characters
/// and the substitutions make of them.
#[derive(Clone, Copy)]
pub(super) struct Classes<'a> {
    table: Option<ClassDefinition<'a>>,
    /// The decoded `table`.
    decoded: Option<&'a [u8]>,
}

impl<'a> Classes<'a> {
    pub(super) fn new(defs: Option<GlyphDefinitions<'a>>, decoded: Option<&'a [u8]>) -> Self {
        Self {
            table: defs.and_then(GlyphDefinitions::glyph_classes),
            decoded,
        }
    }

    /// Whether `GDEF` leaves the classes to the characters.
    pub(super) fn are_missing(self) -> bool {
        self.table.is_none() && self.decoded.is_none()
    }

    #[inline(always)]
    pub(super) fn of(self, glyph: Glyph) -> u16 {
        if glyph.scalar.flags & flags::UNCLASSIFIED != 0 {
            0
        } else if let Some(classes) = self.decoded {
            u16::from(classes.get(usize::from(glyph.id)).copied().unwrap_or(0))
        } else if let Some(classes) = self.table {
            classes.class(glyph.id())
        } else if glyph.class != 0 {
            glyph.class
        } else if unicode::category(glyph.scalar.ch) == unicode::Category::NonspacingMark
            && !is_ignorable(glyph.scalar.ch)
        {
            MARK
        } else {
            BASE
        }
    }
}

pub(super) struct PreparedLookup<'a, 'p> {
    pub(super) lookup: Lookup<'a>,
    pub(super) filter: Filter<'a>,
    compiled: Option<&'p CompiledLookup>,
}

impl<'a, 'p> PreparedLookup<'a, 'p> {
    pub(super) fn new(
        lookup: Lookup<'a>,
        defs: Option<GlyphDefinitions<'a>>,
        classes: Classes<'a>,
        compiled: Option<&'p CompiledLookup>,
    ) -> Self {
        let filter = Filter::new(lookup, defs, classes);
        Self {
            lookup,
            filter,
            compiled,
        }
    }

    #[inline(always)]
    pub(super) fn accepts(&self, glyph: &Glyph, work: &mut Work) -> bool {
        if self.filter.skips(*glyph) {
            return false;
        }
        if let Some(compiled) = self.compiled
            && !compiled.first.may_contain(glyph.id)
        {
            let _ = work.spend(usize::from(compiled.subtable_count));
            return false;
        }
        true
    }
}

/// The joiners that a feature leaves to the font: a lookup matches them like
/// other glyphs instead of skipping them. HarfRust has these as the manual
/// joiners of the shapers, and of `mark` and `mkmk`.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Joiners {
    /// Zero width joiners in the input of a lookup.
    pub(super) zwj: bool,
    /// Zero width non-joiners in the glyphs around the input of a
    /// substitution. Its input never skips them.
    pub(super) zwnj: bool,
}

impl Joiners {
    pub(super) const BOTH: Self = Self {
        zwj: true,
        zwnj: true,
    };

    pub(super) const ZWJ: Self = Self {
        zwj: true,
        zwnj: false,
    };

    /// The joiners that either of two features that share a lookup leaves.
    pub(super) fn merge(self, other: Self) -> Self {
        Self {
            zwj: self.zwj | other.zwj,
            zwnj: self.zwnj | other.zwnj,
        }
    }
}

/// Which sequences of a lookup may not leave the syllable of its first glyph.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Syllables {
    /// The input sequence.
    Input,
    /// All of them, also those before and after the input.
    All,
    /// None.
    Off,
}

#[derive(Clone, Copy)]
pub(super) struct Filter<'a> {
    classes: Classes<'a>,
    attachments: Option<ClassDefinition<'a>>,
    marks: Option<Coverage<'a>>,
    pub(super) flags: u16,
    /// Whether the lookup belongs to `GPOS`.
    positions: bool,
    pub(super) syllables: Syllables,
    /// The forms that the further glyphs of the input need, or zero for all.
    forms: u16,
    joiners: Joiners,
}

impl<'a> Filter<'a> {
    pub(super) fn new(
        lookup: Lookup<'a>,
        defs: Option<GlyphDefinitions<'a>>,
        classes: Classes<'a>,
    ) -> Self {
        let flags = lookup.flags();
        let has_exclusions = flags & 0xFF1E != 0;
        let attachments = if has_exclusions && flags & 0xFF00 != 0 {
            defs.and_then(GlyphDefinitions::mark_attachment_classes)
        } else {
            None
        };
        let marks = if has_exclusions && flags & 0x10 != 0 {
            lookup
                .mark_filtering_set()
                .and_then(|index| defs?.mark_filtering_set(index))
        } else {
            None
        };
        Self {
            classes,
            attachments,
            marks,
            flags,
            positions: false,
            syllables: Syllables::Input,
            forms: 0,
            joiners: Joiners::default(),
        }
    }

    /// The same filter for a lookup of `GSUB` whose input glyphs need
    /// `forms` like the first one, as in HarfRust: the components of a
    /// ligature and the input of a contextual lookup, but not the glyphs
    /// around it. The feature leaves `joiners` to the font.
    pub(super) fn for_input(self, forms: u16, joiners: Joiners) -> Self {
        Self {
            forms,
            joiners,
            ..self
        }
    }

    /// The same filter for a lookup of `GPOS` of a feature that leaves
    /// `joiners` to the font.
    pub(super) fn positioning(self, joiners: Joiners) -> Self {
        Self {
            positions: true,
            joiners,
            ..self
        }
    }

    /// The same filter with other flags than the lookup has.
    pub(super) fn with_flags(self, flags: u16) -> Self {
        Self { flags, ..self }
    }

    #[inline(always)]
    pub(super) fn class(self, glyph: Glyph) -> u16 {
        self.classes.of(glyph)
    }

    #[inline(always)]
    fn has_exclusions(self) -> bool {
        self.flags & 0xFF1E != 0
    }

    #[inline(always)]
    pub(super) fn skips(self, glyph: Glyph) -> bool {
        if !self.has_exclusions() {
            return false;
        }
        match self.class(glyph) {
            BASE => self.flags & 2 != 0,
            LIGATURE => self.flags & 4 != 0,
            MARK if self.flags & IGNORE_MARKS != 0 => true,
            MARK if self.flags & 0x10 != 0 => self
                .marks
                .is_none_or(|marks| marks.index(glyph.id()).is_none()),
            MARK if self.flags & 0xFF00 != 0 => {
                self.attachments.map_or(0, |table| table.class(glyph.id())) != self.flags >> 8
            }
            _ => false,
        }
    }

    /// Whether a lookup with `flags` can skip any glyph whose GDEF class is
    /// represented in `class_mask` (bit `c` set iff a glyph of class `c` is in
    /// the run, using stable GDEF classes).
    #[inline(always)]
    pub(super) fn flags_may_skip_run(flags: u16, class_mask: u8) -> bool {
        if flags & 0xFF1E == 0 {
            return false;
        }
        ((flags & 2 != 0) && (class_mask & (1 << 1) != 0))
            || ((flags & 4 != 0) && (class_mask & (1 << 2) != 0))
            || ((flags & 0xFF18 != 0) && (class_mask & (1 << 3) != 0))
    }

    /// Whether the lookup may skip the glyph of a default ignorable
    /// character, in the `input` sequence or in the glyphs around it. Like in
    /// HarfRust, substitutions do not skip hidden characters, nor non-joiners
    /// in their input, and both skip the joiners that a feature does not
    /// leave to the font.
    #[inline(always)]
    fn skips_ignorable(self, glyph: Glyph, input: bool) -> bool {
        if !glyph.scalar.ignorable() {
            return false;
        }
        match glyph.scalar.ch {
            '\u{200C}' => self.positions || !(input || self.joiners.zwnj),
            '\u{200D}' => !(input && self.joiners.zwj),
            _ => self.positions || !glyph.scalar.hidden(),
        }
    }

    /// The next glyph from `from` in direction `delta` that a lookup of
    /// `GPOS` takes after the one at `from`.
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
            if !self.skips(glyph) && !self.skips_ignorable(glyph, true) {
                return Some(from);
            }
        }
    }

    /// Matches `atoms` sequentially from `from` in direction `delta`, writing
    /// matched indices into `out[..written]` without heap allocation. The
    /// `input` sequence is the one that the lookup changes.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn match_sequence_into<'t>(
        self,
        items: &[Glyph],
        mut from: usize,
        delta: isize,
        atoms: impl IntoIterator<Item = Option<Atom<'t>>>,
        input: bool,
        work: &mut Work,
        mut out: Option<(&mut [usize; MAX_CONTEXT], &mut usize)>,
    ) -> Option<usize> {
        let syllable = items[from].scalar.syllable;
        let within = syllable != 0
            && match self.syllables {
                Syllables::Input => input,
                Syllables::All => true,
                Syllables::Off => false,
            };
        for atom in atoms {
            let atom = atom?;
            loop {
                from = from.checked_add_signed(delta)?;
                let glyph = *items.get(from)?;
                work.step()?;
                if within && glyph.scalar.syllable != syllable {
                    return None;
                }
                if self.skips(glyph) {
                    continue;
                }
                if atom.matches(glyph)
                    && (!input || self.forms == 0 || self.forms & glyph.scalar.forms() != 0)
                {
                    if let Some((buf, len)) = out.as_mut() {
                        if **len >= MAX_CONTEXT {
                            return None;
                        }
                        buf[**len] = from;
                        **len += 1;
                    }
                    break;
                }
                if !self.skips_ignorable(glyph, input) {
                    return None;
                }
            }
        }
        Some(from)
    }

    /// Whether a lookup may take the glyph at `first` together with those at
    /// `rest`, although earlier ligatures have put marks between their
    /// components. Marks of different components stay apart, unless the lookup
    /// is a substitution and skips the ligature that they belong to.
    ///
    /// The specification does not mention this. HarfBuzz and HarfRust look for
    /// the ligature in the output of `GSUB`, and thus find none in `GPOS`.
    pub(super) fn may_join(
        self,
        items: &[Glyph],
        first: usize,
        rest: &[usize],
        work: &mut Work,
    ) -> bool {
        let start = items[first];
        let mut rest = rest.iter().map(|&index| items[index]);
        if !start.belongs_to_component() {
            return rest
                .all(|glyph| !glyph.belongs_to_component() || glyph.ligature == start.ligature);
        }
        rest.all(|glyph| (glyph.ligature, glyph.component) == (start.ligature, start.component))
            || !self.positions
                && items[..first]
                    .iter()
                    .rev()
                    .take_while(|glyph| work.step().is_some() && glyph.ligature == start.ligature)
                    .find(|glyph| glyph.component == 0)
                    .is_some_and(|ligature| self.skips(*ligature))
    }
}

#[derive(Clone, Copy)]
pub(super) enum Atom<'a> {
    Glyph(u16),
    Class(ClassDefinition<'a>, u16),
    Covered(Coverage<'a>),
}

impl Atom<'_> {
    #[inline]
    fn matches(self, glyph: Glyph) -> bool {
        match self {
            Self::Glyph(id) => glyph.id == id,
            Self::Class(table, class) => table.class(glyph.id()) == class,
            Self::Covered(table) => table.index(glyph.id()).is_some(),
        }
    }
}

#[inline]
pub(super) fn coverage(data: &[u8], at: usize) -> Option<Coverage<'_>> {
    Coverage::read(offset(data, at)?).ok()
}

#[inline]
fn class(data: &[u8], at: usize) -> Option<ClassDefinition<'_>> {
    ClassDefinition::read(offset(data, at)?).ok()
}

/// Zero-allocation result of a contextual lookup match.
pub(super) struct Match<'a> {
    input_buf: [usize; MAX_CONTEXT + 1],
    input_len: usize,
    /// The index behind the matched glyphs.
    end: usize,
    actions_data: &'a [u8],
    actions_count: usize,
}

impl<'a> Match<'a> {
    #[inline]
    pub(super) fn input(&self) -> &[usize] {
        &self.input_buf[..self.input_len]
    }

    #[inline]
    pub(super) fn end(&self) -> usize {
        self.end
    }

    /// Follows the lookup of an action that has changed the number of glyphs at
    /// the place `index` of the sequence: the next actions count the glyphs of
    /// the changed sequence. `None` if it is too long for them.
    pub(super) fn resize(&mut self, index: usize, change: isize) -> Option<()> {
        let at = self.input_buf[index];
        // A ligature can take glyphs behind the sequence too.
        let end = self.end.saturating_add_signed(change).max(at);
        let change = end as isize - self.end as isize;
        self.end = end;
        let next = index + 1;
        // New glyphs follow their original. Missing ones were behind the glyph.
        let (from, to) = if change > 0 {
            (next, next + change.unsigned_abs())
        } else {
            let from = next.saturating_add(change.unsigned_abs());
            (from.min(self.input_len), next)
        };
        let len = to + self.input_len - from;
        if len > self.input_buf.len() {
            return None;
        }
        self.input_buf.copy_within(from..self.input_len, to);
        self.input_len = len;
        for (place, slot) in self.input_buf[next..to].iter_mut().enumerate() {
            *slot = at + 1 + place;
        }
        for slot in &mut self.input_buf[to..len] {
            *slot = slot.saturating_add_signed(change);
        }
        Some(())
    }

    #[inline]
    pub(super) fn actions(&self) -> impl Iterator<Item = (usize, u16)> + 'a {
        let data = self.actions_data;
        (0..self.actions_count).filter_map(move |i| {
            let at = i * 4;
            Some((usize::from(u16_at(data, at)?), u16_at(data, at + 2)?))
        })
    }
}

pub(super) fn contextual<'a>(
    data: &'a [u8],
    chain: bool,
    items: &[Glyph],
    index: usize,
    filter: Filter<'_>,
    work: &mut Work,
) -> Option<Match<'a>> {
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
        let Some(rule_data) = offset(rules, 2 + item * 2) else {
            continue;
        };
        if let Some(result) = rule.segment_rule(rule_data, classes, work) {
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
    fn format_three<'d>(&self, data: &'d [u8], work: &mut Work) -> Option<Match<'d>> {
        let mut cursor = 2usize;
        let (
            before_at,
            before_count,
            input_at,
            input_count,
            after_at,
            after_count,
            actions_at,
            actions_count,
        ) = if self.chain {
            let bc = usize::from(u16_at(data, cursor)?);
            if bc > MAX_CONTEXT {
                return None;
            }
            let ba = cursor + 2;
            cursor = ba.checked_add(bc * 2)?;
            let ic = usize::from(u16_at(data, cursor)?);
            if ic == 0 || ic > MAX_CONTEXT {
                return None;
            }
            let ia = cursor + 2;
            cursor = ia.checked_add(ic * 2)?;
            let ac = usize::from(u16_at(data, cursor)?);
            if ac > MAX_CONTEXT {
                return None;
            }
            let aa = cursor + 2;
            cursor = aa.checked_add(ac * 2)?;
            let sc = usize::from(u16_at(data, cursor)?);
            if sc > MAX_CONTEXT {
                return None;
            }
            (ba, bc, ia, ic, aa, ac, cursor + 2, sc)
        } else {
            let ic = usize::from(u16_at(data, cursor)?);
            let sc = usize::from(u16_at(data, cursor + 2)?);
            if ic == 0 || ic > MAX_CONTEXT || sc > MAX_CONTEXT {
                return None;
            }
            let ia = cursor + 4;
            let aa = ia.checked_add(ic * 2)?;
            (0, 0, ia, ic, 0, 0, aa, sc)
        };

        let actions_end = actions_at.checked_add(actions_count * 4)?;
        let actions_data = data.get(actions_at..actions_end)?;

        // Check first input coverage before doing any further work.
        let first_cov = coverage(data, input_at)?;
        first_cov.index(self.items[self.index].id())?;

        // Validate all remaining coverage offsets up front? No, match lazily in
        // exact original order (input[1..], before, after) while preserving
        // validation of the tables we visit — wait: original validated all
        // coverage offsets in `format_three` before matching. Validate bounds
        // cheaply on match, or match directly since malformed fonts with bad
        // offsets return None either way.
        let mut input_buf = [0usize; MAX_CONTEXT + 1];
        input_buf[0] = self.index;
        let mut rest_buf = [0usize; MAX_CONTEXT];
        let mut rest_len = 0usize;
        let input_atoms = (1..input_count).map(|i| {
            let cov = coverage(data, input_at + i * 2)?;
            Some(Atom::Covered(cov))
        });
        let last_input = self.filter.match_sequence_into(
            self.items,
            self.index,
            1,
            input_atoms,
            true,
            work,
            Some((&mut rest_buf, &mut rest_len)),
        )?;
        let rest = &rest_buf[..rest_len];
        if !self.filter.may_join(self.items, self.index, rest, work) {
            return None;
        }
        input_buf[1..1 + rest_len].copy_from_slice(rest);

        let before_atoms = (0..before_count).map(|i| {
            let cov = coverage(data, before_at + i * 2)?;
            Some(Atom::Covered(cov))
        });
        self.filter.match_sequence_into(
            self.items,
            self.index,
            -1,
            before_atoms,
            false,
            work,
            None,
        )?;

        let after_atoms = (0..after_count).map(|i| {
            let cov = coverage(data, after_at + i * 2)?;
            Some(Atom::Covered(cov))
        });
        self.filter.match_sequence_into(
            self.items,
            last_input,
            1,
            after_atoms,
            false,
            work,
            None,
        )?;

        Some(Match {
            input_buf,
            input_len: 1 + rest_len,
            end: last_input + 1,
            actions_data,
            actions_count,
        })
    }

    fn segment_rule<'d>(
        &self,
        data: &'d [u8],
        classes: Option<[ClassDefinition<'_>; 3]>,
        work: &mut Work,
    ) -> Option<Match<'d>> {
        let mut cursor = 0usize;
        let (
            before_at,
            before_count,
            input_at,
            input_count,
            after_at,
            after_count,
            actions_at,
            actions_count,
        ) = if self.chain {
            let bc = usize::from(u16_at(data, cursor)?);
            if bc > MAX_CONTEXT {
                return None;
            }
            let ba = cursor + 2;
            cursor = ba.checked_add(bc * 2)?;
            let ic = usize::from(u16_at(data, cursor)?.checked_sub(1)?);
            if ic > MAX_CONTEXT {
                return None;
            }
            let ia = cursor + 2;
            cursor = ia.checked_add(ic * 2)?;
            let ac = usize::from(u16_at(data, cursor)?);
            if ac > MAX_CONTEXT {
                return None;
            }
            let aa = cursor + 2;
            cursor = aa.checked_add(ac * 2)?;
            let sc = usize::from(u16_at(data, cursor)?);
            if sc > MAX_CONTEXT {
                return None;
            }
            (ba, bc, ia, ic, aa, ac, cursor + 2, sc)
        } else {
            let ic = usize::from(u16_at(data, cursor)?.checked_sub(1)?);
            let sc = usize::from(u16_at(data, cursor + 2)?);
            if ic > MAX_CONTEXT || sc > MAX_CONTEXT {
                return None;
            }
            let ia = cursor + 4;
            let aa = ia.checked_add(ic * 2)?;
            (0, 0, ia, ic, 0, 0, aa, sc)
        };

        let actions_end = actions_at.checked_add(actions_count * 4)?;
        let actions_data = data.get(actions_at..actions_end)?;

        let atom_at = |which: usize, base: usize, i: usize| -> Option<Atom<'_>> {
            let value = u16_at(data, base + i * 2)?;
            Some(if let Some(classes) = classes {
                Atom::Class(classes[which], value)
            } else {
                Atom::Glyph(value)
            })
        };

        let mut input_buf = [0usize; MAX_CONTEXT + 1];
        input_buf[0] = self.index;
        let mut rest_buf = [0usize; MAX_CONTEXT];
        let mut rest_len = 0usize;
        let last_input = self.filter.match_sequence_into(
            self.items,
            self.index,
            1,
            (0..input_count).map(|i| atom_at(1, input_at, i)),
            true,
            work,
            Some((&mut rest_buf, &mut rest_len)),
        )?;
        let rest = &rest_buf[..rest_len];
        if !self.filter.may_join(self.items, self.index, rest, work) {
            return None;
        }
        input_buf[1..1 + rest_len].copy_from_slice(rest);

        self.filter.match_sequence_into(
            self.items,
            self.index,
            -1,
            (0..before_count).map(|i| atom_at(0, before_at, i)),
            false,
            work,
            None,
        )?;

        self.filter.match_sequence_into(
            self.items,
            last_input,
            1,
            (0..after_count).map(|i| atom_at(2, after_at, i)),
            false,
            work,
            None,
        )?;

        Some(Match {
            input_buf,
            input_len: 1 + rest_len,
            end: last_input + 1,
            actions_data,
            actions_count,
        })
    }
}
