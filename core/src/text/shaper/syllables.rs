//! The syllables that HarfRust finds in text of its Indic, Khmer and Myanmar
//! shapers, and those of them that are broken.
//!
//! OpenType leaves open how a shaper divides text into syllables. HarfRust
//! does it like HarfBuzz: every character has a category, and at each place
//! the longest syllable that a rule of the shaper's grammar allows comes next,
//! of the first rule that allows it. A syllable is broken if it starts with a
//! sign that needs a consonant before it, such as a vowel sign at the start of
//! the text. The shaper then writes a dotted circle for the consonant.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

mod grammars;

/// The shapers that divide text into syllables by a grammar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Grammar {
    Indic,
    Khmer,
    Myanmar,
}

/// A syllable without a base.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Broken {
    /// The characters of the syllable.
    pub(super) range: Range<usize>,
    /// The character before which the dotted circle goes: the first one, or
    /// the one after a repha that starts the syllable.
    pub(super) circle: usize,
}

/// The broken syllables of `text`, in order.
pub(super) fn broken(grammar: Grammar, text: impl Iterator<Item = char>) -> Vec<Broken> {
    let categories: Vec<u8> = text.map(grammars::category).collect();
    let (machine, broken_rule) = match grammar {
        Grammar::Indic => (indic(), grammars::indic::BROKEN),
        Grammar::Khmer => (khmer(), grammars::khmer::BROKEN),
        Grammar::Myanmar => (myanmar(), grammars::myanmar::BROKEN),
    };
    let mut found = Vec::new();
    machine.syllables(&categories, |range, rule| {
        if rule == broken_rule {
            let circle = grammars::circle(grammar, &categories, range.clone());
            found.push(Broken { range, circle });
        }
    });
    found
}

fn indic() -> &'static Machine {
    static MACHINE: OnceLock<Machine> = OnceLock::new();
    MACHINE.get_or_init(|| Machine::new(grammars::indic::RULES))
}

fn khmer() -> &'static Machine {
    static MACHINE: OnceLock<Machine> = OnceLock::new();
    MACHINE.get_or_init(|| Machine::new(grammars::khmer::RULES))
}

fn myanmar() -> &'static Machine {
    static MACHINE: OnceLock<Machine> = OnceLock::new();
    MACHINE.get_or_init(|| Machine::new(grammars::myanmar::RULES))
}

/// A pattern of categories, written like the rules of HarfBuzz's grammars.
#[derive(Clone, Copy)]
enum Pattern {
    /// One character of the categories in the mask.
    One(u64),
    /// The patterns in order.
    All(&'static [Pattern]),
    /// One of the patterns.
    Any(&'static [Pattern]),
    /// The pattern or nothing.
    Maybe(&'static Pattern),
    /// The pattern any number of times, or not at all.
    Many(&'static Pattern),
}

/// One character of the `categories`.
const fn one(categories: &[u8]) -> Pattern {
    let mut mask = 0;
    let mut at = 0;
    while at < categories.len() {
        mask |= 1 << categories[at];
        at += 1;
    }
    Pattern::One(mask)
}

/// Any one character.
const ANY: Pattern = Pattern::One(u64::MAX);

/// The state that no syllable continues from.
const DEAD: u16 = u16::MAX;

/// How far a syllable may be read past the longest one found so far before
/// the places and states that earlier syllables read through are remembered.
const LOOKAHEAD: usize = 64;

/// The rules of a grammar as a deterministic automaton over the categories.
struct Machine {
    /// The state after each state and category, or [`DEAD`].
    next: Vec<[u16; 64]>,
    /// The first rule that allows a syllable that ends in each state.
    rules: Vec<Option<u8>>,
}

/// A state of a nondeterministic automaton that [`Machine::new`] builds from
/// the rules and turns into a deterministic one.
enum Node {
    /// A character of the categories in the mask, then the node.
    Category(u64, usize),
    /// Any of the nodes.
    Split(Vec<usize>),
    /// The end of a syllable of the rule.
    End(u8),
}

impl Machine {
    fn new(rules: &[Pattern]) -> Self {
        let mut nodes = Vec::new();
        let mut starts = Vec::new();
        for (rule, pattern) in rules.iter().enumerate() {
            nodes.push(Node::End(u8::try_from(rule).unwrap_or(u8::MAX)));
            let end = nodes.len() - 1;
            starts.push(Self::add(&mut nodes, *pattern, end));
        }
        let mut sets = vec![Self::closure(&nodes, &starts)];
        let mut states = HashMap::new();
        states.insert(sets[0].clone(), 0);
        let mut machine = Self {
            next: Vec::new(),
            rules: Vec::new(),
        };
        while let Some(set) = sets.get(machine.next.len()).cloned() {
            let mut row = [DEAD; 64];
            for (category, next) in (0..64).zip(row.iter_mut()) {
                let targets: Vec<usize> = set
                    .iter()
                    .filter_map(|&node| match nodes[node] {
                        Node::Category(mask, to) if (mask >> category) & 1 != 0 => Some(to),
                        _ => None,
                    })
                    .collect();
                if targets.is_empty() {
                    continue;
                }
                let target = Self::closure(&nodes, &targets);
                *next = *states.entry(target).or_insert_with_key(|target| {
                    sets.push(target.clone());
                    u16::try_from(sets.len() - 1).unwrap_or(DEAD)
                });
            }
            machine.next.push(row);
            machine.rules.push(
                set.iter()
                    .filter_map(|&node| match nodes[node] {
                        Node::End(rule) => Some(rule),
                        _ => None,
                    })
                    .min(),
            );
        }
        machine
    }

    /// Adds the nodes of `pattern`, followed by the node `next`, and returns
    /// the first one.
    fn add(nodes: &mut Vec<Node>, pattern: Pattern, next: usize) -> usize {
        match pattern {
            Pattern::One(mask) => {
                nodes.push(Node::Category(mask, next));
            }
            Pattern::All(parts) => {
                return parts
                    .iter()
                    .rev()
                    .fold(next, |next, part| Self::add(nodes, *part, next));
            }
            Pattern::Any(parts) => {
                let starts = parts
                    .iter()
                    .map(|part| Self::add(nodes, *part, next))
                    .collect();
                nodes.push(Node::Split(starts));
            }
            Pattern::Maybe(part) => {
                let start = Self::add(nodes, *part, next);
                nodes.push(Node::Split(vec![start, next]));
            }
            Pattern::Many(part) => {
                nodes.push(Node::Split(Vec::new()));
                let split = nodes.len() - 1;
                let start = Self::add(nodes, *part, split);
                nodes[split] = Node::Split(vec![start, next]);
                return split;
            }
        }
        nodes.len() - 1
    }

    /// The nodes that read a character or end a syllable, reachable from
    /// `from` without reading one.
    fn closure(nodes: &[Node], from: &[usize]) -> Vec<usize> {
        let mut seen = vec![false; nodes.len()];
        let mut stack = from.to_vec();
        let mut set = Vec::new();
        while let Some(node) = stack.pop() {
            if std::mem::replace(&mut seen[node], true) {
                continue;
            }
            match &nodes[node] {
                Node::Split(next) => stack.extend(next),
                _ => set.push(node),
            }
        }
        set.sort_unstable();
        set
    }

    /// Calls `found` with each syllable of `categories` and its rule.
    fn syllables(&self, categories: &[u8], mut found: impl FnMut(Range<usize>, u8)) {
        // The state in which a syllable that started at a place read the
        // character there, after it had read far past the longest syllable.
        // A later syllable that reaches the same place in the same state ends
        // where it would end without reading on: had the earlier one found a
        // syllable from there on, the later one could not have started before.
        // So a run of joiners costs as much time as the characters in it.
        let mut seen: Vec<(u16, usize)> = Vec::new();
        let mut start = 0;
        while start < categories.len() {
            let mut state = 0;
            let (mut end, mut rule) = (start, u8::MAX);
            for (at, &category) in categories.iter().enumerate().skip(start) {
                if at >= end.max(start) + LOOKAHEAD {
                    if seen.is_empty() {
                        seen.resize(categories.len(), (DEAD, 0));
                    }
                    if let Some(entry) = seen.get_mut(at) {
                        if entry.0 == state && entry.1 < start {
                            break;
                        }
                        *entry = (state, start);
                    }
                }
                state = self
                    .next
                    .get(usize::from(state))
                    .and_then(|row| row.get(usize::from(category & 63)))
                    .copied()
                    .unwrap_or(DEAD);
                if state == DEAD {
                    break;
                }
                if let Some(Some(found)) = self.rules.get(usize::from(state)) {
                    (end, rule) = (at + 1, *found);
                }
            }
            // The last rule of each grammar allows any one character.
            let end = end.max(start + 1);
            found(start..end, rule);
            start = end;
        }
    }
}
