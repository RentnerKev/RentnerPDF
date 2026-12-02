//! The CSS subset of SVG documents: `style` attributes and `<style>`
//! sheets with type, class, id and universal selectors, compounds of them
//! and the descendant and child combinators.
//!
//! Matching needs no backtracking: one pass over the elements in document
//! order keeps, per selector, which prefixes of its compounds match the
//! element and which match any of its ancestors (bit sets), so the work is
//! linear in elements × compounds and checked against a fixed budget before
//! it starts. Selectors with attribute, pseudo-class or sibling parts,
//! at-rules and other CSS are skipped (and reported by the converter).

use std::collections::HashMap;

use roxmltree::{Document, Node, NodeId};

/// Element × compound steps the matching may take.
pub(super) const MAX_SELECTOR_STEPS: u64 = 50_000_000;

/// Ancestor states the matching keeps at most: nesting depth × selectors
/// with combinators (16 bytes each).
const MAX_SELECTOR_STATES: u64 = 4_000_000;

/// Compounds per selector at most (one bit each).
const MAX_COMPOUNDS: usize = 64;

/// A `name: value` declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Declaration<'a> {
    /// ASCII lowercase as written; unknown names are kept and ignored later.
    pub(super) name: &'a str,
    pub(super) value: &'a str,
    pub(super) important: bool,
}

/// The declarations of a `style` attribute or a rule's block. Malformed
/// declarations are skipped up to the next `;`.
pub(super) fn declarations(text: &str) -> Vec<Declaration<'_>> {
    let mut list = Vec::new();
    for item in split_top_level(text, b';') {
        let Some((name, value)) = item.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') {
            continue;
        }
        let mut value = value.trim();
        let mut important = false;
        if let Some(index) = value.rfind('!')
            && value
                .get(index + 1..)
                .is_some_and(|rest| rest.trim().eq_ignore_ascii_case("important"))
        {
            value = value.get(..index).unwrap_or_default().trim_end();
            important = true;
        }
        if value.is_empty() {
            continue;
        }
        list.push(Declaration {
            name,
            value,
            important,
        });
    }
    list
}

/// Splits at `separator` outside quotes and parentheses.
fn split_top_level(text: &str, separator: u8) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let (mut start, mut depth, mut quote) = (0, 0_u32, None::<u8>);
    for (index, &byte) in bytes.iter().enumerate() {
        match (quote, byte) {
            (Some(open), _) if byte == open => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(byte),
            (None, b'(') => depth = depth.saturating_add(1),
            (None, b')') => depth = depth.saturating_sub(1),
            (None, _) if byte == separator && depth == 0 => {
                parts.push(text.get(start..index).unwrap_or_default());
                start = index + 1;
            }
            (None, _) => {}
        }
    }
    parts.push(text.get(start..).unwrap_or_default());
    parts
}

/// Removes `/* comments */`; an unterminated comment runs to the end.
pub(super) fn strip_comments(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        output.push_str(rest.get(..start).unwrap_or_default());
        output.push(' ');
        rest = match rest.get(start + 2..).and_then(|after| after.find("*/").map(|end| (after, end))) {
            Some((after, end)) => after.get(end + 2..).unwrap_or_default(),
            None => "",
        };
    }
    output.push_str(rest);
    output
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Compound {
    /// `None` for `*` or no type.
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

impl Compound {
    fn matches(&self, node: Node<'_, '_>) -> bool {
        if self
            .tag
            .as_deref()
            .is_some_and(|tag| tag != node.tag_name().name())
        {
            return false;
        }
        if self
            .id
            .as_deref()
            .is_some_and(|id| node.attribute("id") != Some(id))
        {
            return false;
        }
        if self.classes.is_empty() {
            return true;
        }
        let classes = node.attribute("class").unwrap_or_default();
        self.classes
            .iter()
            .all(|class| classes.split_ascii_whitespace().any(|own| own == class))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Combinator {
    Descendant,
    Child,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Selector {
    /// Left to right; the combinator joins a compound to the one before.
    compounds: Vec<(Combinator, Compound)>,
    /// `(ids, classes, types)`.
    specificity: (u32, u32, u32),
}

/// Parses one selector of the subset; `None` for anything else.
fn parse_selector(text: &str) -> Option<Selector> {
    let mut compounds: Vec<(Combinator, Compound)> = Vec::new();
    let mut combinator = Combinator::Descendant;
    let mut specificity = (0_u32, 0_u32, 0_u32);
    let bytes = text.as_bytes();
    let mut index = 0;
    let name_end = |from: usize| {
        let mut end = from;
        while bytes
            .get(end)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') || *byte >= 0x80)
        {
            end += 1;
        }
        end
    };
    loop {
        let mut spaces = false;
        while bytes.get(index).is_some_and(|byte| byte.is_ascii_whitespace()) {
            index += 1;
            spaces = true;
        }
        let Some(&byte) = bytes.get(index) else {
            break;
        };
        if byte == b'>' {
            if compounds.is_empty() {
                return None;
            }
            combinator = Combinator::Child;
            index += 1;
            continue;
        }
        if !compounds.is_empty() && !spaces && combinator == Combinator::Descendant {
            // Two compounds without a combinator: not a selector we read.
            return None;
        }
        let mut compound = Compound::default();
        let mut empty = true;
        loop {
            match bytes.get(index) {
                Some(b'*') => index += 1,
                Some(b'#') => {
                    let end = name_end(index + 1);
                    if end == index + 1 || compound.id.is_some() {
                        return None;
                    }
                    compound.id = Some(text.get(index + 1..end)?.to_owned());
                    specificity.0 += 1;
                    index = end;
                }
                Some(b'.') => {
                    let end = name_end(index + 1);
                    if end == index + 1 {
                        return None;
                    }
                    compound.classes.push(text.get(index + 1..end)?.to_owned());
                    specificity.1 += 1;
                    index = end;
                }
                Some(byte) if byte.is_ascii_alphabetic() || *byte == b'_' => {
                    if !empty {
                        return None;
                    }
                    let end = name_end(index);
                    compound.tag = Some(text.get(index..end)?.to_owned());
                    specificity.2 += 1;
                    index = end;
                }
                Some(byte) if byte.is_ascii_whitespace() || *byte == b'>' => break,
                None => break,
                // Attribute selectors, pseudo-classes, sibling combinators.
                Some(_) => return None,
            }
            empty = false;
        }
        if empty {
            return None;
        }
        compounds.push((combinator, compound));
        combinator = Combinator::Descendant;
        if compounds.len() > MAX_COMPOUNDS {
            return None;
        }
    }
    if compounds.is_empty() || combinator == Combinator::Child {
        return None;
    }
    Some(Selector {
        compounds,
        specificity,
    })
}

/// A parsed `<style>` sheet: selectors and the declarations of their rules.
#[derive(Debug, Default)]
pub(super) struct StyleSheet<'a> {
    selectors: Vec<Selector>,
    /// The rule of each selector, as an index into `rules`.
    selector_rules: Vec<usize>,
    rules: Vec<Vec<Declaration<'a>>>,
    /// Something was skipped: an at-rule or a selector outside the subset.
    pub(super) skipped: bool,
}

impl<'a> StyleSheet<'a> {
    /// Adds the rules of one sheet's text (comments already removed).
    pub(super) fn add(&mut self, css: &'a str) {
        let mut rest = css;
        loop {
            rest = rest.trim_start();
            // HTML comment tokens are allowed around sheets.
            if let Some(after) = rest.strip_prefix("<!--").or_else(|| rest.strip_prefix("-->")) {
                rest = after;
                continue;
            }
            if rest.is_empty() {
                break;
            }
            if rest.starts_with('@') {
                self.skipped = true;
                rest = skip_at_rule(rest);
                continue;
            }
            let Some(open) = rest.find('{') else {
                break;
            };
            let prelude = rest.get(..open).unwrap_or_default();
            let after = rest.get(open + 1..).unwrap_or_default();
            let (block, next) = match after.find('}') {
                Some(close) => (
                    after.get(..close).unwrap_or_default(),
                    after.get(close + 1..).unwrap_or_default(),
                ),
                None => (after, ""),
            };
            rest = next;
            let declarations = declarations(block);
            let rule = self.rules.len();
            let mut any = false;
            for text in prelude.split(',') {
                match parse_selector(text.trim()) {
                    Some(selector) => {
                        self.selectors.push(selector);
                        self.selector_rules.push(rule);
                        any = true;
                    }
                    None => self.skipped = true,
                }
            }
            if any {
                self.rules.push(declarations);
            } else {
                // Keep rule indices aligned with nothing to apply.
                self.rules.push(Vec::new());
            }
        }
    }

    fn compound_count(&self) -> u64 {
        self.selectors
            .iter()
            .map(|selector| selector.compounds.len() as u64)
            .sum()
    }

    /// The declarations that apply to every element, in cascade order
    /// (specificity, then source order), split into normal and important
    /// ones.
    ///
    /// # Errors
    ///
    /// [`TooComplex`] when matching would exceed the fixed budgets.
    pub(super) fn match_all(
        &self,
        document: &Document<'_>,
        elements: u64,
        depth: u32,
    ) -> Result<HashMap<NodeId, Vec<Declaration<'a>>>, TooComplex> {
        let mut matched: HashMap<NodeId, Vec<Declaration<'a>>> = HashMap::new();
        if self.selectors.is_empty() {
            return Ok(matched);
        }
        if elements.saturating_mul(self.compound_count()) > MAX_SELECTOR_STEPS {
            return Err(TooComplex);
        }
        // Selectors with combinators keep a state per nesting level.
        let tracked: Vec<usize> = (0..self.selectors.len())
            .filter(|&index| {
                self.selectors
                    .get(index)
                    .is_some_and(|selector| selector.compounds.len() > 1)
            })
            .collect();
        if u64::from(depth).saturating_mul(tracked.len() as u64) > MAX_SELECTOR_STATES {
            return Err(TooComplex);
        }
        // Per level of the current element's ancestors: per tracked
        // selector, the prefixes matching that element and any above it.
        let mut levels: Vec<Vec<(u64, u64)>> = Vec::new();
        let mut path: Vec<NodeId> = Vec::new();
        for node in document.root().descendants().filter(Node::is_element) {
            // Pop levels until the parent is on top.
            let parent = node.parent().filter(Node::is_element).map(|parent| parent.id());
            while let Some(top) = path.last() {
                if Some(*top) == parent {
                    break;
                }
                path.pop();
                levels.pop();
            }
            let empty = Vec::new();
            let parent_states = levels.last().unwrap_or(&empty);
            let mut states = Vec::with_capacity(tracked.len());
            let mut hits: Vec<(usize, (u32, u32, u32))> = Vec::new();
            let mut tracked_index = 0;
            for (index, selector) in self.selectors.iter().enumerate() {
                if selector.compounds.len() == 1 {
                    if selector
                        .compounds
                        .first()
                        .is_some_and(|(_, compound)| compound.matches(node))
                    {
                        hits.push((index, selector.specificity));
                    }
                    continue;
                }
                let (parent_matched, parent_any) = parent_states
                    .get(tracked_index)
                    .copied()
                    .unwrap_or((0, 0));
                let any = parent_any | parent_matched;
                let mut own = 0_u64;
                for (position, (combinator, compound)) in selector.compounds.iter().enumerate() {
                    let ready = match (position, combinator) {
                        (0, _) => true,
                        (_, Combinator::Descendant) => any & (1 << (position - 1)) != 0,
                        (_, Combinator::Child) => parent_matched & (1 << (position - 1)) != 0,
                    };
                    if ready && compound.matches(node) {
                        own |= 1 << position;
                    }
                }
                if own & (1 << (selector.compounds.len() - 1)) != 0 {
                    hits.push((index, selector.specificity));
                }
                states.push((own, any));
                tracked_index += 1;
            }
            path.push(node.id());
            levels.push(states);
            if hits.is_empty() {
                continue;
            }
            // Stable: equal specificity keeps source order.
            hits.sort_by_key(|(_, specificity)| *specificity);
            let list = matched.entry(node.id()).or_default();
            for (index, _) in hits {
                if let Some(rule) = self
                    .selector_rules
                    .get(index)
                    .and_then(|rule| self.rules.get(*rule))
                {
                    list.extend(rule.iter().copied());
                }
            }
        }
        Ok(matched)
    }
}

/// Matching the sheet would exceed the fixed budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TooComplex;

/// Skips an at-rule: up to its `;`, or its block with nested blocks.
fn skip_at_rule(text: &str) -> &str {
    let bytes = text.as_bytes();
    let mut depth = 0_u32;
    for (index, &byte) in bytes.iter().enumerate() {
        match byte {
            b';' if depth == 0 => return text.get(index + 1..).unwrap_or_default(),
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return text.get(index + 1..).unwrap_or_default();
                }
            }
            _ => {}
        }
    }
    ""
}
