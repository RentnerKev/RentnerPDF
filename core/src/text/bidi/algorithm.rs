//! The Unicode Bidirectional Algorithm (UAX #9) up to the resolved
//! embedding levels of each paragraph: paragraphs and their levels
//! (P1–P3), explicit embeddings, overrides and isolates (X1–X10), weak
//! types (W1–W7), bracket pairs and other neutrals (N0–N2) and implicit
//! levels (I1, I2). Lines are reordered afterwards (`reorder_visual`, L2).
//!
//! Characters removed by X9 (embedding and override controls, boundary
//! neutrals such as ZWJ or the soft hyphen) take no part in the rules
//! after X9; UAX #9 leaves their level open, and they get the level of
//! the character before them (the paragraph level at its start), so
//! they never split a run.
//!
//! The work is linear in the text apart from bracket pairs, whose stack
//! is limited to 63 entries (BD16); nothing recurses, and the directional
//! status stack is limited to depth 125 (BD2).

use std::ops::Range;

use Class::{
    AL, AN, B, BN, CS, EN, ES, ET, FSI, L, LRE, LRI, LRO, NSM, ON, PDF, PDI, R, RLE, RLI, RLO, S,
    WS,
};

/// The `Bidi_Class` values (UAX #9, table 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(
    clippy::upper_case_acronyms,
    reason = "the short names UAX #9 uses throughout its rules"
)]
pub(crate) enum Class {
    L,
    R,
    AL,
    EN,
    ES,
    ET,
    AN,
    CS,
    NSM,
    BN,
    B,
    S,
    WS,
    ON,
    LRE,
    LRO,
    RLE,
    RLO,
    PDF,
    LRI,
    RLI,
    FSI,
    PDI,
}

impl Class {
    /// With an automatic or LTR base direction, these classes leave the
    /// explicit level at zero. W7 resolves EN to L because the last strong
    /// type (or sos) is L, and N0–N2 resolve all neutrals to L. I1 therefore
    /// leaves every level at zero, including the inherited levels of BN.
    pub(super) fn permits_level_zero(self) -> bool {
        matches!(self, L | EN | ES | ET | CS | NSM | BN | B | S | WS | ON)
    }
}

/// A paired bracket (BD14, BD15): the opening bracket of its pair,
/// canonically decomposed, and whether this one opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bracket {
    pub(crate) pair: char,
    pub(crate) opens: bool,
}

/// One paragraph (P1): its characters, including the closing paragraph
/// separator, and its embedding level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Paragraph {
    pub(crate) chars: Range<usize>,
    pub(crate) level: u8,
}

/// The deepest explicit embedding level (BD2).
const MAX_DEPTH: u8 = 125;
/// The bracket stack of BD16.
const MAX_BRACKETS: usize = 63;

/// Resolves the embedding level of every character of a text, one class
/// per character: splits it into paragraphs after each paragraph separator
/// (P1), gives each the level `default` (0 or 1) or finds it (P2, P3), and
/// resolves the levels of its characters. `bracket` describes the
/// character at an index if it is a paired bracket.
pub(crate) fn resolve(
    classes: &[Class],
    bracket: &dyn Fn(usize) -> Option<Bracket>,
    default: Option<u8>,
    levels: &mut Vec<u8>,
    paragraphs: &mut Vec<Paragraph>,
) {
    levels.clear();
    levels.resize(classes.len(), 0);
    paragraphs.clear();
    let mut start = 0;
    while start < classes.len() {
        let end = classes[start..]
            .iter()
            .position(|&class| class == B)
            .map_or(classes.len(), |separator| start + separator + 1);
        let level = paragraph(
            &classes[start..end],
            &|index| bracket(start + index),
            default,
            &mut levels[start..end],
        );
        paragraphs.push(Paragraph {
            chars: start..end,
            level,
        });
        start = end;
    }
}

/// Resolves one paragraph and returns its level.
fn paragraph(
    original: &[Class],
    bracket: &dyn Fn(usize) -> Option<Bracket>,
    default: Option<u8>,
    levels: &mut [u8],
) -> u8 {
    let mut classes = original.to_vec();
    let level = first_strong(&mut classes, default);
    let mut types = classes.clone();
    explicit(&classes, level, &mut types, levels);
    // W1 and N0 need the types after X1–X8.
    let explicit_types = types.clone();
    let kept: Vec<usize> = (0..classes.len())
        .filter(|&index| !removed(classes[index]))
        .collect();
    for sequence in isolating_run_sequences(&classes, levels, &kept, level) {
        let mut run = Sequence {
            chars: sequence.chars,
            sos: sequence.sos,
            eos: sequence.eos,
            embedding: if levels[sequence.first].is_multiple_of(2) {
                L
            } else {
                R
            },
            types: &mut types,
        };
        run.weak();
        run.brackets(bracket, &explicit_types);
        run.neutrals();
        for &index in &run.chars {
            levels[index] = implicit(levels[index], run.types[index]);
        }
    }
    for index in 0..classes.len() {
        if removed(classes[index]) {
            levels[index] = index.checked_sub(1).map_or(level, |before| levels[before]);
        }
    }
    level
}

/// P2, P3 with `default` unset, and X5c: the paragraph level and the
/// direction of every first-strong isolate from the first strong character
/// outside nested isolates (FSI becomes LRI or RLI; without one it stays
/// FSI and acts as LRI).
fn first_strong(classes: &mut [Class], default: Option<u8>) -> u8 {
    let mut level = default;
    // Isolate initiators not yet closed by a PDI, innermost last.
    let mut isolates = Vec::new();
    for index in 0..classes.len() {
        match classes[index] {
            class @ (L | R | AL) => match isolates.last() {
                Some(&initiator) => {
                    if classes[initiator] == FSI {
                        classes[initiator] = if class == L { LRI } else { RLI };
                    }
                }
                None => {
                    level.get_or_insert(u8::from(class != L));
                }
            },
            LRI | RLI | FSI => isolates.push(index),
            PDI => {
                isolates.pop();
            }
            _ => {}
        }
    }
    level.unwrap_or(0)
}

/// An entry of the directional status stack (X1).
#[derive(Clone, Copy)]
struct Status {
    level: u8,
    /// The type characters get under an override (X4, X5).
    overrides: Option<Class>,
    isolate: bool,
}

/// X1–X8: the explicit embedding level of every character and the types
/// directional overrides force.
fn explicit(classes: &[Class], level: u8, types: &mut [Class], levels: &mut [u8]) {
    let base = Status {
        level,
        overrides: None,
        isolate: false,
    };
    // At most 125 entries above `base`.
    let mut stack: Vec<Status> = Vec::new();
    let mut overflow_isolates = 0usize;
    let mut overflow_embeddings = 0usize;
    let mut valid_isolates = 0usize;
    for (index, &class) in classes.iter().enumerate() {
        let top = stack.last().copied().unwrap_or(base);
        match class {
            // X2–X5.
            RLE | LRE | RLO | LRO => {
                levels[index] = top.level;
                let next = next_level(top.level, matches!(class, RLE | RLO));
                if next <= MAX_DEPTH && overflow_isolates == 0 && overflow_embeddings == 0 {
                    stack.push(Status {
                        level: next,
                        overrides: match class {
                            RLO => Some(R),
                            LRO => Some(L),
                            _ => None,
                        },
                        isolate: false,
                    });
                } else if overflow_isolates == 0 {
                    overflow_embeddings += 1;
                }
            }
            // X5a–X5c; an FSI without a strong character acts as LRI.
            RLI | LRI | FSI => {
                levels[index] = top.level;
                if let Some(forced) = top.overrides {
                    types[index] = forced;
                }
                let next = next_level(top.level, class == RLI);
                if next <= MAX_DEPTH && overflow_isolates == 0 && overflow_embeddings == 0 {
                    valid_isolates += 1;
                    stack.push(Status {
                        level: next,
                        overrides: None,
                        isolate: true,
                    });
                } else {
                    overflow_isolates += 1;
                }
            }
            // X6a.
            PDI => {
                if overflow_isolates > 0 {
                    overflow_isolates -= 1;
                } else if valid_isolates > 0 {
                    overflow_embeddings = 0;
                    while let Some(entry) = stack.pop() {
                        if entry.isolate {
                            break;
                        }
                    }
                    valid_isolates -= 1;
                }
                let top = stack.last().copied().unwrap_or(base);
                levels[index] = top.level;
                if let Some(forced) = top.overrides {
                    types[index] = forced;
                }
            }
            // X7.
            PDF => {
                if overflow_isolates == 0 {
                    if overflow_embeddings > 0 {
                        overflow_embeddings -= 1;
                    } else if !top.isolate && !stack.is_empty() {
                        stack.pop();
                    }
                }
                levels[index] = stack.last().map_or(level, |entry| entry.level);
            }
            // X8: a paragraph separator ends every embedding.
            B => levels[index] = level,
            // Removed by X9; the level is only a placeholder.
            BN => levels[index] = top.level,
            // X6.
            _ => {
                levels[index] = top.level;
                if let Some(forced) = top.overrides {
                    types[index] = forced;
                }
            }
        }
    }
}

/// The least odd (right-to-left) or even level above `level`.
fn next_level(level: u8, rtl: bool) -> u8 {
    if rtl {
        (level + 1) | 1
    } else {
        (level + 2) & !1
    }
}

/// X9: classes the rules after X9 ignore.
fn removed(class: Class) -> bool {
    matches!(class, RLE | LRE | RLO | LRO | PDF | BN)
}

fn is_isolate_initiator(class: Class) -> bool {
    matches!(class, LRI | RLI | FSI)
}

/// An isolating run sequence (BD13) with its start and end types (X10).
struct RunSequence {
    chars: Vec<usize>,
    first: usize,
    sos: Class,
    eos: Class,
}

/// X10: the isolating run sequences of a paragraph from its level runs
/// (BD7) over the characters X9 keeps.
fn isolating_run_sequences(
    classes: &[Class],
    levels: &[u8],
    kept: &[usize],
    level: u8,
) -> Vec<RunSequence> {
    // Level runs as ranges of `kept`.
    let mut runs: Vec<Range<usize>> = Vec::new();
    let mut start = 0;
    for position in 1..=kept.len() {
        if position == kept.len() || levels[kept[position]] != levels[kept[position - 1]] {
            runs.push(start..position);
            start = position;
        }
    }
    // BD9: the matching PDI of every isolate initiator.
    let mut matching = vec![None; classes.len()];
    let mut open = Vec::new();
    for &index in kept {
        if is_isolate_initiator(classes[index]) {
            open.push(index);
        } else if classes[index] == PDI
            && let Some(initiator) = open.pop()
        {
            matching[initiator] = Some(index);
        }
    }
    // BD13: a run ending with an isolate initiator continues at the run
    // its matching PDI starts.
    let mut sequences: Vec<Vec<usize>> = Vec::new();
    let mut continues_at = vec![None; classes.len()];
    for run in runs {
        let first = kept[run.start];
        let id = match continues_at[first] {
            Some(id) => id,
            None => {
                sequences.push(Vec::new());
                sequences.len() - 1
            }
        };
        sequences[id].extend(run.clone());
        let last = kept[run.end - 1];
        if let Some(pdi) = matching[last] {
            continues_at[pdi] = Some(id);
        }
    }
    let class_of = |level: u8| if level.is_multiple_of(2) { L } else { R };
    sequences
        .into_iter()
        .filter_map(|positions| {
            let (&first, &last) = (positions.first()?, positions.last()?);
            let own = levels[kept[first]];
            let before = first.checked_sub(1).map_or(level, |p| levels[kept[p]]);
            let after = if is_isolate_initiator(classes[kept[last]]) {
                level
            } else {
                kept.get(last + 1).map_or(level, |&index| levels[index])
            };
            Some(RunSequence {
                first: kept[first],
                sos: class_of(own.max(before)),
                eos: class_of(own.max(after)),
                chars: positions.into_iter().map(|p| kept[p]).collect(),
            })
        })
        .collect()
}

/// An isolating run sequence while its types are resolved.
struct Sequence<'a> {
    chars: Vec<usize>,
    sos: Class,
    eos: Class,
    /// The embedding direction: L for an even level, R for an odd one.
    embedding: Class,
    types: &'a mut [Class],
}

impl Sequence<'_> {
    fn ty(&self, position: usize) -> Class {
        self.types[self.chars[position]]
    }

    fn set(&mut self, position: usize, class: Class) {
        self.types[self.chars[position]] = class;
    }

    /// W1–W7.
    fn weak(&mut self) {
        let count = self.chars.len();
        // W1: a nonspacing mark takes the type before it; after an isolate
        // initiator or PDI it becomes ON.
        let mut before = self.sos;
        for position in 0..count {
            if self.ty(position) == NSM {
                let class = if matches!(before, LRI | RLI | FSI | PDI) {
                    ON
                } else {
                    before
                };
                self.set(position, class);
            }
            before = self.ty(position);
        }
        // W2: EN after AL (the last strong type) becomes AN; W3: AL
        // becomes R.
        let mut strong = self.sos;
        for position in 0..count {
            match self.ty(position) {
                class @ (L | R) => strong = class,
                AL => {
                    strong = AL;
                    self.set(position, R);
                }
                EN if strong == AL => self.set(position, AN),
                _ => {}
            }
        }
        // W4: one separator between two numbers of the same kind.
        for position in 1..count.saturating_sub(1) {
            let class = match (
                self.ty(position - 1),
                self.ty(position),
                self.ty(position + 1),
            ) {
                (EN, ES | CS, EN) => EN,
                (AN, CS, AN) => AN,
                _ => continue,
            };
            self.set(position, class);
        }
        // W5: terminators next to a European number.
        let mut position = 0;
        while position < count {
            if self.ty(position) != ET {
                position += 1;
                continue;
            }
            let start = position;
            while position < count && self.ty(position) == ET {
                position += 1;
            }
            let numeric = (start > 0 && self.ty(start - 1) == EN)
                || (position < count && self.ty(position) == EN);
            if numeric {
                for terminator in start..position {
                    self.set(terminator, EN);
                }
            }
        }
        // W6: remaining separators and terminators; W7: EN after L.
        let mut strong = self.sos;
        for position in 0..count {
            match self.ty(position) {
                ES | ET | CS => self.set(position, ON),
                class @ (L | R) => strong = class,
                EN if strong == L => self.set(position, L),
                _ => {}
            }
        }
    }

    /// N0: bracket pairs take the embedding direction when they enclose
    /// a strong type of it, else the opposite direction when they enclose
    /// that and it is also the context before them.
    fn brackets(&mut self, bracket: &dyn Fn(usize) -> Option<Bracket>, explicit: &[Class]) {
        let mut pairs = Vec::new();
        let mut stack: Vec<(char, usize)> = Vec::new();
        for position in 0..self.chars.len() {
            if self.ty(position) != ON {
                continue;
            }
            let Some(found) = bracket(self.chars[position]) else {
                continue;
            };
            if found.opens {
                if stack.len() == MAX_BRACKETS {
                    // BD16 discards every pair in the sequence on overflow.
                    return;
                }
                stack.push((found.pair, position));
            } else if let Some(depth) = stack.iter().rposition(|&(pair, _)| pair == found.pair) {
                pairs.push((stack[depth].1, position));
                stack.truncate(depth);
            }
        }
        pairs.sort_unstable();
        let strong = |class: Class| match class {
            L => Some(L),
            R | EN | AN => Some(R),
            _ => None,
        };
        for (open, close) in pairs {
            let mut opposite = false;
            let mut resolved = None;
            for position in open + 1..close {
                match strong(self.ty(position)) {
                    Some(class) if class == self.embedding => {
                        resolved = Some(class);
                        break;
                    }
                    Some(_) => opposite = true,
                    None => {}
                }
            }
            if resolved.is_none() && opposite {
                let context = (0..open)
                    .rev()
                    .find_map(|position| strong(self.ty(position)))
                    .unwrap_or(self.sos);
                resolved = Some(context);
            }
            let Some(class) = resolved else {
                continue;
            };
            for bracket in [open, close] {
                self.set(bracket, class);
                // Nonspacing marks after a bracket follow it.
                for position in bracket + 1..self.chars.len() {
                    if explicit[self.chars[position]] != NSM {
                        break;
                    }
                    self.set(position, class);
                }
            }
        }
    }

    /// N1, N2: neutrals and isolate controls between two strong types of
    /// the same direction (numbers count as R) take it, others the
    /// embedding direction.
    fn neutrals(&mut self) {
        let count = self.chars.len();
        let direction = |class: Class| if class == L { L } else { R };
        let mut position = 0;
        while position < count {
            if !matches!(self.ty(position), B | S | WS | ON | LRI | RLI | FSI | PDI) {
                position += 1;
                continue;
            }
            let start = position;
            while position < count
                && matches!(self.ty(position), B | S | WS | ON | LRI | RLI | FSI | PDI)
            {
                position += 1;
            }
            let before = start
                .checked_sub(1)
                .map_or(self.sos, |p| direction(self.ty(p)));
            let after = if position < count {
                direction(self.ty(position))
            } else {
                self.eos
            };
            let class = if before == after {
                before
            } else {
                self.embedding
            };
            for neutral in start..position {
                self.set(neutral, class);
            }
        }
    }
}

/// I1, I2.
fn implicit(level: u8, class: Class) -> u8 {
    match (level.is_multiple_of(2), class) {
        (true, R) | (false, L | EN | AN) => level + 1,
        (true, AN | EN) => level + 2,
        _ => level,
    }
}
