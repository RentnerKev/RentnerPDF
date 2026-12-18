//! The Universal Shaping Engine: the categories of its characters, the
//! syllables of its grammar, and what it does between the stages of `GSUB`.
//!
//! Microsoft's specification gives each character a category, from the
//! Indic properties of Unicode and data of its own, and finds syllables with
//! a grammar over them. Both are those of HarfRust, which follows HarfBuzz.

use std::collections::HashMap;
use std::sync::OnceLock;

use self::category::*;
use super::scripts::{DOTTED_CIRCLE, Form, Scalar, flags, joins_like_arabic};
use super::substitution::{Universal, merge_clusters};
use super::unicode_data::USE_CATEGORY;
use super::{Glyph, Work};

/// The categories that the grammar and the reordering tell apart. The
/// numbers are those of the generated table, which follows HarfBuzz; the
/// grammar treats categories without a name here like `O`.
mod category {
    /// Other characters, such as punctuation.
    pub(super) const O: u8 = 0;
    /// A base: a consonant, an independent vowel or a number.
    pub(super) const B: u8 = 1;
    /// A number that joins others with a number joiner.
    pub(super) const N: u8 = 4;
    /// A generic base, such as a placeholder or a dash, which takes marks.
    pub(super) const GB: u8 = 5;
    /// Joiners and variation selectors, which the grammar skips.
    pub(super) const CGJ: u8 = 6;
    /// A subjoined consonant.
    pub(super) const SUB: u8 = 11;
    /// A halant, after which a base belongs to the same syllable.
    pub(super) const H: u8 = 12;
    /// A number joiner.
    pub(super) const HN: u8 = 13;
    /// The zero width non-joiner.
    pub(super) const ZWNJ: u8 = 14;
    /// A repha, which a font writes after the base.
    pub(super) const R: u8 = 18;
    /// A vowel sign written before the base.
    pub(super) const V_PRE: u8 = 22;
    /// A vowel modifier written before the base.
    pub(super) const VM_PRE: u8 = 23;
    // Final consonants, medial consonants, consonant modifiers, vowel signs,
    // vowel modifiers and symbol modifiers, above, below, after or before
    // the base.
    pub(super) const F_ABV: u8 = 24;
    pub(super) const F_BLW: u8 = 25;
    pub(super) const F_PST: u8 = 26;
    pub(super) const M_ABV: u8 = 27;
    pub(super) const M_BLW: u8 = 28;
    pub(super) const M_PST: u8 = 29;
    pub(super) const M_PRE: u8 = 30;
    pub(super) const CM_ABV: u8 = 31;
    pub(super) const CM_BLW: u8 = 32;
    pub(super) const V_ABV: u8 = 33;
    pub(super) const V_BLW: u8 = 34;
    pub(super) const V_PST: u8 = 35;
    pub(super) const VM_ABV: u8 = 37;
    pub(super) const VM_BLW: u8 = 38;
    pub(super) const VM_PST: u8 = 39;
    pub(super) const SM_ABV: u8 = 41;
    pub(super) const SM_BLW: u8 = 42;
    /// A consonant with a stacker.
    pub(super) const CS: u8 = 43;
    /// An invisible stacker.
    pub(super) const IS: u8 = 44;
    // Modifiers of final consonants.
    pub(super) const FM_ABV: u8 = 45;
    pub(super) const FM_BLW: u8 = 46;
    pub(super) const FM_PST: u8 = 47;
    /// The sakot of Tai Tham, which joins consonants.
    pub(super) const SK: u8 = 48;
    // Egyptian hieroglyphs and their joiners, segments, modifiers and
    // mirrors.
    pub(super) const G: u8 = 49;
    pub(super) const J: u8 = 50;
    pub(super) const SB: u8 = 51;
    pub(super) const SE: u8 = 52;
    /// A halant that is also a vowel modifier.
    pub(super) const HVM: u8 = 53;
    pub(super) const HM: u8 = 54;
    pub(super) const HR: u8 = 55;
    /// A killer that ends a syllable and goes before the base.
    pub(super) const RK: u8 = 56;
}

fn category(ch: char) -> u8 {
    USE_CATEGORY.get(ch)
}

/// The categories of the glyphs after which a repha goes.
const POST_BASE: u64 = bits(&[
    F_ABV, F_BLW, F_PST, FM_ABV, FM_BLW, FM_PST, M_ABV, M_BLW, M_PST, M_PRE, V_ABV, V_BLW, V_PST,
    V_PRE, VM_ABV, VM_BLW, VM_PST, VM_PRE,
]);

const fn bits(categories: &[u8]) -> u64 {
    let mut set = 0;
    let mut at = 0;
    while at < categories.len() {
        set |= 1 << categories[at];
        at += 1;
    }
    set
}

/// The kinds of syllables, numbered like in HarfBuzz. A syllable keeps its
/// kind in the low four bits of [`Scalar::syllable`].
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Kind {
    ViramaTerminated = 1,
    SakotTerminated,
    Standard,
    NumberJoinerTerminated,
    Numeral,
    Symbol,
    Hieroglyph,
    Broken,
    NonCluster,
}

impl Kind {
    fn of(syllable: u32) -> u32 {
        syllable & 0xF
    }

    fn is(self, syllable: u32) -> bool {
        Self::of(syllable) == self as u32
    }
}

/// Finds the syllables of the characters of `scalars`, and marks the glyphs
/// that `rphf` and the topographical features apply to.
pub(super) fn find_syllables(scalars: &mut [Scalar], script: &[u8; 4]) {
    let topographical = !joins_like_arabic(script);
    let categories: Vec<u8> = scalars.iter().map(|scalar| category(scalar.ch)).collect();
    for scalar in scalars.iter_mut() {
        scalar.syllable = 0;
        scalar.flags &= !flags::REPH_RANGE;
        if topographical {
            scalar.form = Form::None;
        }
    }
    segment(scalars, &categories);
    let mut start = 0;
    // The syllable before, if letters join it, and its form.
    let mut previous: Option<(usize, Form)> = None;
    while start < scalars.len() {
        let syllable = scalars[start].syllable;
        let end = scalars[start..]
            .iter()
            .position(|scalar| scalar.syllable != syllable)
            .map_or(scalars.len(), |length| start + length);
        // `rphf` applies to a repha, or else to the first three glyphs.
        let reph = if categories[start] == R {
            1
        } else {
            (end - start).min(3)
        };
        for scalar in &mut scalars[start..start + reph] {
            scalar.flags |= flags::REPH_RANGE;
        }
        if topographical {
            // A generic base takes marks, but joins no neighbours.
            let base = start + usize::from(matches!(categories[start], R | CS));
            let generic = base < end && categories[base] == GB;
            let joins = !generic
                && ![Kind::Hieroglyph, Kind::NonCluster, Kind::Symbol]
                    .iter()
                    .any(|kind| kind.is(syllable));
            if joins {
                let after =
                    previous.is_some_and(|(_, form)| matches!(form, Form::Isolated | Form::Final));
                if let Some((at, form)) = previous.filter(|_| after) {
                    let form = if form == Form::Final {
                        Form::Medial
                    } else {
                        Form::Initial
                    };
                    for scalar in &mut scalars[at..start] {
                        scalar.form = form;
                    }
                }
                let form = if after { Form::Final } else { Form::Isolated };
                for scalar in &mut scalars[start..end] {
                    scalar.form = form;
                }
                previous = Some((start, form));
            } else {
                previous = None;
            }
            // A non-joiner stays in the syllable before it.
            if categories[start..end].contains(&ZWNJ) {
                previous = None;
            }
        }
        start = end;
    }
}

/// Gives the glyphs the syllables that the grammar finds, by the longest
/// match and the first rule among equally long ones, like the scanner that
/// HarfBuzz generates with Ragel.
fn segment(scalars: &mut [Scalar], categories: &[u8]) {
    // The grammar skips joiners, and a non-joiner before a mark. They belong
    // to the syllable before them.
    let included: Vec<usize> = (0..scalars.len())
        .filter(|&at| match categories[at] {
            CGJ => false,
            ZWNJ => (at + 1..scalars.len())
                .find(|&next| categories[next] != CGJ)
                .is_none_or(|next| !super::unicode::category(scalars[next].ch).is_mark()),
            _ => true,
        })
        .collect();
    let machine = machine();
    let mut runs = SegmentRuns::default();
    let mut serial = 1;
    let mut at = 0;
    while at < included.len() {
        let mut state = START;
        let mut token = (at + 1, Kind::NonCluster);
        let mut next = at;
        while let Some(&glyph) = included.get(next) {
            let Some(following) = machine.next(state, categories[glyph]) else {
                break;
            };
            state = following;
            next += 1;
            if let Some(kind) = machine.accepts[state] {
                token = (next, kind);
            } else if machine.waits[state] && !runs.end_in_hieroglyph(next, &included, categories) {
                break;
            }
        }
        let (end, kind) = token;
        let first = included[at];
        let last = included.get(end).copied().unwrap_or(scalars.len());
        for scalar in &mut scalars[first..last] {
            scalar.syllable = (serial << 4) | kind as u32;
        }
        // Like in HarfBuzz, four bits count the syllables.
        serial = serial % 15 + 1;
        at = end;
    }
}

/// Whether runs of segment beginnings end in a hieroglyph, remembered for
/// the run that the scanner is in, so that a long run takes linear time.
#[derive(Default)]
struct SegmentRuns {
    start: usize,
    end: usize,
    hieroglyph: bool,
}

impl SegmentRuns {
    /// Whether the glyphs from `at` in `included` are segment beginnings and
    /// then a hieroglyph.
    fn end_in_hieroglyph(&mut self, at: usize, included: &[usize], categories: &[u8]) -> bool {
        if !(self.start..self.end).contains(&at) {
            let end = (at..included.len())
                .find(|&next| categories[included[next]] != SB)
                .unwrap_or(included.len());
            *self = Self {
                start: at,
                end: end.max(at + 1),
                hieroglyph: included
                    .get(end)
                    .is_some_and(|&glyph| categories[glyph] == G),
            };
        }
        self.hieroglyph
    }
}

/// The state that the scanner starts each syllable in.
const START: usize = 0;

/// The grammar as a deterministic automaton over categories.
struct Machine {
    /// The next state for each state and category, or `u16::MAX`.
    next: Vec<[u16; 64]>,
    /// The kind of syllable that ends in each state, if one does.
    accepts: Vec<Option<Kind>>,
    /// The states in which only segment beginnings and then a hieroglyph can
    /// lead to a syllable.
    waits: Vec<bool>,
}

impl Machine {
    fn next(&self, state: usize, category: u8) -> Option<usize> {
        let next = *self.next[state].get(usize::from(category))?;
        (next != u16::MAX).then_some(usize::from(next))
    }
}

fn machine() -> &'static Machine {
    static MACHINE: OnceLock<Machine> = OnceLock::new();
    MACHINE.get_or_init(|| Automaton::build(&grammar()))
}

/// A regular expression over the categories of glyphs.
#[derive(Clone)]
enum Expr {
    /// One glyph of one of the categories of the set.
    Glyph(u64),
    Seq(Vec<Expr>),
    Alt(Vec<Expr>),
    Star(Box<Expr>),
}

fn one(categories: &[u8]) -> Expr {
    Expr::Glyph(bits(categories))
}

fn seq<const N: usize>(items: [Expr; N]) -> Expr {
    Expr::Seq(items.into())
}

fn alt<const N: usize>(items: [Expr; N]) -> Expr {
    Expr::Alt(items.into())
}

fn star(item: Expr) -> Expr {
    Expr::Star(Box::new(item))
}

fn opt(item: Expr) -> Expr {
    alt([item, seq([])])
}

fn plus(item: Expr) -> Expr {
    seq([item.clone(), star(item)])
}

/// The rules of the grammar of the specification, in the order in which they
/// win over equally long matches, and the kinds of the syllables they find.
fn grammar() -> Vec<(Expr, Kind)> {
    let any = |categories: &[u8]| star(one(categories));
    let halant = one(&[H, HVM, IS, SK]);
    let consonant_modifiers = seq([
        any(&[CM_ABV]),
        any(&[CM_BLW]),
        star(seq([
            alt([seq([halant, one(&[B])]), one(&[SUB])]),
            any(&[CM_ABV]),
            any(&[CM_BLW]),
        ])),
    ]);
    let medial_consonants = seq([
        opt(one(&[M_PRE])),
        opt(one(&[M_ABV])),
        opt(one(&[M_BLW])),
        opt(one(&[M_PST])),
    ]);
    let dependent_vowels = alt([
        seq([any(&[V_PRE]), any(&[V_ABV]), any(&[V_BLW]), any(&[V_PST])]),
        one(&[H]),
    ]);
    let vowel_modifiers = seq([
        opt(one(&[HVM])),
        any(&[VM_PRE]),
        any(&[VM_ABV]),
        any(&[VM_BLW]),
        any(&[VM_PST]),
    ]);
    let final_consonants = seq([any(&[F_ABV]), any(&[F_BLW]), any(&[F_PST])]);
    let final_modifiers = alt([seq([any(&[FM_ABV]), any(&[FM_BLW])]), opt(one(&[FM_PST]))]);
    let start = seq([opt(one(&[R, CS])), one(&[B, GB])]);
    let middle = seq([
        consonant_modifiers.clone(),
        medial_consonants,
        dependent_vowels,
        vowel_modifiers,
        star(seq([one(&[SK]), one(&[B])])),
    ]);
    let complex_tail = seq([middle.clone(), final_consonants, final_modifiers]);
    let joined_numbers = seq([star(seq([one(&[HN]), one(&[N])])), one(&[HN])]);
    let numeral_tail = plus(seq([one(&[HN]), one(&[N])]));
    let symbol_tail = alt([
        seq([plus(one(&[SM_ABV])), any(&[SM_BLW])]),
        plus(one(&[SM_BLW])),
    ]);
    let virama_tail = seq([consonant_modifiers, one(&[IS, RK])]);
    let sakot_tail = seq([middle, one(&[SK])]);
    let tail = alt([
        complex_tail.clone(),
        sakot_tail.clone(),
        symbol_tail,
        virama_tail.clone(),
    ]);
    let hieroglyph = seq([one(&[G]), opt(one(&[HR])), opt(one(&[HM])), any(&[SE])]);
    let non_joiner = || opt(one(&[ZWNJ]));
    vec![
        (
            seq([start.clone(), virama_tail, non_joiner()]),
            Kind::ViramaTerminated,
        ),
        (
            seq([start.clone(), sakot_tail, non_joiner()]),
            Kind::SakotTerminated,
        ),
        (seq([start, complex_tail, non_joiner()]), Kind::Standard),
        (
            seq([one(&[N]), joined_numbers.clone(), non_joiner()]),
            Kind::NumberJoinerTerminated,
        ),
        (
            seq([one(&[N]), opt(numeral_tail.clone()), non_joiner()]),
            Kind::Numeral,
        ),
        (
            seq([one(&[O, GB, SB]), opt(tail.clone()), non_joiner()]),
            Kind::Symbol,
        ),
        (
            seq([
                any(&[SB]),
                hieroglyph.clone(),
                star(seq([one(&[J]), any(&[SB]), opt(hieroglyph)])),
                non_joiner(),
            ]),
            Kind::Hieroglyph,
        ),
        (one(&[FM_PST]), Kind::NonCluster),
        (
            seq([
                opt(one(&[R])),
                alt([tail, joined_numbers, numeral_tail]),
                non_joiner(),
            ]),
            Kind::Broken,
        ),
        (Expr::Glyph(u64::MAX), Kind::NonCluster),
    ]
}

/// The positions of a Glushkov automaton of the grammar, from which
/// [`Automaton::build`] makes a deterministic one.
#[derive(Default)]
struct Automaton {
    /// The categories of each position.
    glyphs: Vec<u64>,
    /// The positions that can follow each position.
    follow: Vec<Vec<usize>>,
}

impl Automaton {
    /// Adds the positions of `expr`, and returns whether it matches nothing,
    /// and its first and last positions.
    fn add(&mut self, expr: &Expr) -> (bool, Vec<usize>, Vec<usize>) {
        match expr {
            Expr::Glyph(categories) => {
                let at = self.glyphs.len();
                self.glyphs.push(*categories);
                self.follow.push(Vec::new());
                (false, vec![at], vec![at])
            }
            Expr::Seq(items) => {
                let (mut empty, mut first, mut last): (_, Vec<usize>, Vec<usize>) =
                    (true, Vec::new(), Vec::new());
                for item in items {
                    let (item_empty, item_first, item_last) = self.add(item);
                    for &at in &last {
                        self.follow[at].extend(&item_first);
                    }
                    if empty {
                        first.extend(&item_first);
                    }
                    if item_empty {
                        last.extend(item_last);
                    } else {
                        last = item_last;
                    }
                    empty &= item_empty;
                }
                (empty, first, last)
            }
            Expr::Alt(items) => {
                let (mut empty, mut first, mut last): (_, Vec<usize>, Vec<usize>) =
                    (false, Vec::new(), Vec::new());
                for item in items {
                    let (item_empty, item_first, item_last) = self.add(item);
                    empty |= item_empty;
                    first.extend(item_first);
                    last.extend(item_last);
                }
                (empty, first, last)
            }
            Expr::Star(item) => {
                let (_, first, last) = self.add(item);
                for &at in &last {
                    self.follow[at].extend(&first);
                }
                (true, first, last)
            }
        }
    }

    /// The deterministic automaton of `rules` by the subset construction.
    /// A state is a set of positions; [`START`] is the empty one, before the
    /// first glyph.
    fn build(rules: &[(Expr, Kind)]) -> Machine {
        let mut automaton = Self::default();
        let mut starts = Vec::new();
        // The rule that each last position ends.
        let mut ends = Vec::new();
        for (rule, (expr, kind)) in rules.iter().enumerate() {
            let (_, first, last) = automaton.add(expr);
            starts.extend(first);
            for at in last {
                ends.push((at, rule, *kind));
            }
        }
        starts.sort_unstable();
        starts.dedup();
        let accepts = |state: &[usize]| {
            ends.iter()
                .filter(|(at, ..)| state.contains(at))
                .min_by_key(|(_, rule, _)| *rule)
                .map(|&(.., kind)| kind)
        };
        let mut states: Vec<Vec<usize>> = vec![Vec::new()];
        let mut ids: HashMap<Vec<usize>, usize> = HashMap::from([(Vec::new(), START)]);
        let mut machine = Machine {
            next: Vec::new(),
            accepts: Vec::new(),
            waits: Vec::new(),
        };
        let mut current = 0;
        while current < states.len() {
            let followers = if current == START {
                starts.clone()
            } else {
                let mut followers: Vec<usize> = states[current]
                    .iter()
                    .flat_map(|&at| automaton.follow[at].iter().copied())
                    .collect();
                followers.sort_unstable();
                followers.dedup();
                followers
            };
            let mut next = [u16::MAX; 64];
            for (category, target) in next.iter_mut().enumerate() {
                let state: Vec<usize> = followers
                    .iter()
                    .copied()
                    .filter(|&at| automaton.glyphs[at] & (1 << category) != 0)
                    .collect();
                if state.is_empty() {
                    continue;
                }
                let id = *ids.entry(state.clone()).or_insert_with(|| {
                    states.push(state);
                    states.len() - 1
                });
                *target = u16::try_from(id).unwrap_or(u16::MAX);
            }
            machine.next.push(next);
            machine.accepts.push(if current == START {
                None
            } else {
                accepts(&states[current])
            });
            current += 1;
        }
        for state in 0..machine.next.len() {
            let next = &machine.next[state];
            let waits = state != START
                && machine.accepts[state].is_none()
                && usize::from(next[usize::from(SB)]) == state
                && next[usize::from(G)] != u16::MAX
                && next.iter().enumerate().all(|(category, &target)| {
                    matches!(category as u8, SB | G) || target == u16::MAX
                });
            machine.waits.push(waits);
        }
        machine
    }
}

/// Finds the syllables in the glyphs of `items` again. HarfRust only looks
/// for them after the lookups of the first stages, which may have taken
/// glyphs apart or together.
pub(super) fn resegment(items: &mut [Glyph], work: &mut Work, script: &[u8; 4]) -> Option<()> {
    work.spend(items.len())?;
    let mut scalars: Vec<Scalar> = items.iter().map(|glyph| glyph.scalar).collect();
    find_syllables(&mut scalars, script);
    for (glyph, scalar) in items.iter_mut().zip(scalars) {
        glyph.scalar = scalar;
    }
    Some(())
}

/// Does what the Universal Shaping Engine does between the stages `from` and
/// `to` of [`super::features`], and returns whether it added dotted circles.
pub(super) fn pause(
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
            let reordered = [
                Kind::ViramaTerminated,
                Kind::SakotTerminated,
                Kind::Standard,
                Kind::Symbol,
                Kind::Broken,
            ]
            .iter()
            .any(|kind| kind.is(syllable));
            if reordered {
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
    if !items
        .iter()
        .any(|glyph| Kind::Broken.is(glyph.scalar.syllable))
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
        if Kind::Broken.is(first.scalar.syllable) {
            let base = start
                + items[start..end]
                    .iter()
                    .take_while(|glyph| current_category(glyph) == R)
                    .count();
            output.extend_from_slice(&items[start..base]);
            output.push(Glyph::new(
                circle,
                Scalar {
                    ch: DOTTED_CIRCLE,
                    flags: flags::UNCLASSIFIED,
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

/// The category of a glyph, which the stages of `rphf` and `pref` can change.
fn current_category(glyph: &Glyph) -> u8 {
    if glyph.scalar.flags & flags::PRE_BASE != 0 {
        V_PRE
    } else if glyph.scalar.flags & flags::REPHA != 0 {
        R
    } else {
        category(glyph.scalar.ch)
    }
}

fn is_halant(glyph: &Glyph) -> bool {
    matches!(current_category(glyph), H | HVM | IS) && !glyph.ligated
}

/// Moves a repha behind the base and pre-base glyphs before it, as the
/// specification of the Universal Shaping Engine says.
fn reorder_syllable(items: &mut [Glyph], work: &mut Work, start: usize, end: usize) -> Option<()> {
    if current_category(&items[start]) == R && end - start > 1 {
        // Before the first glyph after the base, or at the end.
        for at in start + 1..end {
            let after_base =
                POST_BASE & (1 << current_category(&items[at])) != 0 || is_halant(&items[at]);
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
        } else if matches!(current_category(&glyph), V_PRE | VM_PRE)
            && glyph.component == 0
            && first < at
        {
            merge_clusters(items, work, first, at + 1)?;
            items[first..=at].rotate_right(1);
        }
    }
    Some(())
}
