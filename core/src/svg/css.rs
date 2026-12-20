//! The CSS subset of SVG documents: `style` attributes and `<style>`
//! sheets with type, class, id and universal selectors, compounds of them
//! and the descendant and child combinators.
//!
//! Matching needs no backtracking: one pass over the elements in document
//! order keeps, per selector, which prefixes of its compounds match the
//! element and which match any of its ancestors (bit sets), so the work is
//! linear in elements × selector terms. The number of selector states and
//! the declarations produced by matching also have fixed budgets. Selectors
//! with attribute, pseudo-class or sibling parts,
//! at-rules and other CSS are skipped (and reported by the converter).

use std::ops::Range;

use super::source_range;
use crate::hash::FxHashMap;
use crate::style::{CssValueSyntax, split_top_level_with};
use crate::xml::{Document, Node, NodeId};

/// Element × selector term steps the matching may take.
pub(super) const MAX_SELECTOR_STEPS: u64 = 50_000_000;

/// Ancestor states the matching keeps at most: nesting depth × selectors
/// with combinators (16 bytes each).
const MAX_SELECTOR_STATES: u64 = 4_000_000;

/// Compounds per selector at most (one bit each).
const MAX_COMPOUNDS: usize = 64;

/// Total bytes of stylesheet text per SVG, before allocating parsed rules.
pub(super) const MAX_STYLESHEET_BYTES: usize = 4 * 1024 * 1024;
const MAX_SELECTORS: usize = 32_768;

/// Bytes of declarations and their values, including repeated matches or
/// evaluations in referenced instances.
pub(super) const MAX_CASCADE_BYTES: usize = 64 * 1024 * 1024;

/// A `name: value` declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Declaration<'a> {
    /// A presentation property or the `font` shorthand, in any ASCII case.
    pub(super) name: &'a str,
    pub(super) value: &'a str,
    pub(super) important: bool,
}

/// The declarations of a `style` attribute or a rule's block. Malformed
/// declarations are skipped up to the next `;`.
pub(super) fn declarations(text: &str) -> Vec<Declaration<'_>> {
    let mut list = Vec::new();
    for item in split_top_level_with(text, ';', CssValueSyntax::Svg) {
        let Some((name, value)) = item.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if !super::style::is_style_property(&super::style::ascii_lowercase(name)) {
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

/// Removes `/* comments */`; an unterminated comment runs to the end.
/// `/*` inside a quoted string is text. A string ends at its unescaped
/// closing quote or, unterminated, at the end of its line.
pub(super) fn strip_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut output = String::with_capacity(text.len());
    // Text from `copied` on is not in `output` yet.
    let mut copied = 0;
    let mut index = 0;
    let mut quote = None;
    while let Some(&byte) = bytes.get(index) {
        match (quote, byte) {
            (Some(_), b'\\') => index += 1,
            (Some(_), b'\n' | b'\r' | b'\x0c') => quote = None,
            (Some(open), _) if byte == open => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(byte),
            (None, b'/') if bytes.get(index + 1) == Some(&b'*') => {
                output.push_str(text.get(copied..index).unwrap_or_default());
                output.push(' ');
                index = text
                    .get(index + 2..)
                    .and_then(|after| after.find("*/"))
                    .map_or(bytes.len(), |end| index + 2 + end + 2);
                copied = index;
                continue;
            }
            (None, _) => {}
        }
        index += 1;
    }
    output.push_str(text.get(copied..).unwrap_or_default());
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
    fn matches(&self, tag: &str, id: Option<&str>, has_class: impl Fn(&str) -> bool) -> bool {
        self.tag.as_deref().is_none_or(|name| name == tag)
            && self.id.as_deref().is_none_or(|name| Some(name) == id)
            && self.classes.iter().all(|class| has_class(class))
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
    if text.len() > 1024 {
        return None;
    }
    let mut compounds: Vec<(Combinator, Compound)> = Vec::new();
    let mut combinator = Combinator::Descendant;
    let mut specificity = (0_u32, 0_u32, 0_u32);
    let bytes = text.as_bytes();
    let mut index = 0;
    let name_end = |from: usize| {
        let mut end = from;
        while bytes.get(end).is_some_and(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') || *byte >= 0x80
        }) {
            end += 1;
        }
        end
    };
    loop {
        let mut spaces = false;
        while bytes
            .get(index)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            index += 1;
            spaces = true;
        }
        let Some(&byte) = bytes.get(index) else {
            break;
        };
        if byte == b'>' {
            if compounds.is_empty() || combinator == Combinator::Child {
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
                Some(b'*') if empty => index += 1,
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

/// A declaration's slices in the combined stylesheet source. The 4 MiB
/// stylesheet limit keeps the offsets small on native and WebAssembly.
#[derive(Debug, Clone)]
struct SheetDeclaration {
    name: Range<u32>,
    value: Range<u32>,
    important: bool,
}

impl SheetDeclaration {
    fn new(source: &str, declaration: Declaration<'_>) -> Result<Self, TooComplex> {
        // Both slices were produced by parsing a section of this source.
        let range = |text: &str| -> Result<Range<u32>, TooComplex> {
            let range = source_range(source, text).ok_or(TooComplex)?;
            Ok(u32::try_from(range.start).map_err(|_| TooComplex)?
                ..u32::try_from(range.end).map_err(|_| TooComplex)?)
        };
        Ok(Self {
            name: range(declaration.name)?,
            value: range(declaration.value)?,
            important: declaration.important,
        })
    }

    fn resolve<'a>(&self, source: &'a str) -> Declaration<'a> {
        Declaration {
            name: &source[self.name.start as usize..self.name.end as usize],
            value: &source[self.value.start as usize..self.value.end as usize],
            important: self.important,
        }
    }
}

/// The stylesheet source and the declarations matched once for each node.
pub(super) struct MatchedStyles {
    source: String,
    matches: FxHashMap<NodeId, Vec<SheetDeclaration>>,
    pub(super) skipped: bool,
}

impl MatchedStyles {
    #[inline(never)]
    pub(super) fn new(
        sheets: Vec<String>,
        document: &Document<'_>,
        elements: u64,
        depth: u32,
    ) -> Result<Self, TooComplex> {
        if sheets.is_empty() {
            return Ok(Self {
                source: String::new(),
                matches: FxHashMap::default(),
                skipped: false,
            });
        }
        let mut sheets = sheets.into_iter();
        let mut source = sheets.next().unwrap_or_default();
        source.reserve_exact(sheets.as_slice().iter().map(String::len).sum());
        let mut sheet = StyleSheet::default();
        sheet.add(&source, &source, elements)?;
        for css in sheets {
            let start = source.len();
            source.push_str(&css);
            // Parse each sheet separately so incomplete rules cannot cross a
            // style element boundary.
            sheet.add(&source, &source[start..], elements)?;
        }
        let matches = sheet.match_all(document, depth)?;
        Ok(Self {
            source,
            matches,
            skipped: sheet.skipped,
        })
    }

    #[inline]
    pub(super) fn has_declarations(&self, id: NodeId) -> bool {
        !self.matches.is_empty() && self.matches.contains_key(&id)
    }

    pub(super) fn declarations(&self, id: NodeId) -> impl Iterator<Item = Declaration<'_>> + Clone {
        self.matches
            .get(&id)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|declaration| declaration.resolve(&self.source))
    }

    pub(super) fn cost(&self) -> usize {
        self.matches
            .values()
            .fold(self.source.capacity(), |bytes, decls| {
                bytes.saturating_add(
                    decls
                        .capacity()
                        .saturating_mul(std::mem::size_of::<SheetDeclaration>()),
                )
            })
    }
}

/// A parsed `<style>` sheet: selectors and the declarations of their rules.
#[derive(Debug, Default)]
struct StyleSheet {
    selectors: Vec<Selector>,
    /// The rule of each selector, as an index into `rules`.
    selector_rules: Vec<usize>,
    rules: Vec<Vec<SheetDeclaration>>,
    rule_bytes: Vec<usize>,
    selector_cost: u64,
    /// Something was skipped: an at-rule or a selector outside the subset.
    skipped: bool,
}

impl StyleSheet {
    /// Adds the rules of one sheet's text (comments already removed).
    fn add(&mut self, source: &str, css: &str, elements: u64) -> Result<(), TooComplex> {
        let mut rest = css;
        loop {
            rest = rest.trim_start();
            // HTML comment tokens are allowed around sheets.
            if let Some(after) = rest
                .strip_prefix("<!--")
                .or_else(|| rest.strip_prefix("-->"))
            {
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
                        // Charge for visiting the compounds and hashing the class names.
                        self.selector_cost += selector
                            .compounds
                            .iter()
                            .map(|(_, part)| {
                                1 + part
                                    .classes
                                    .iter()
                                    .map(|name| name.len() as u64 + 1)
                                    .sum::<u64>()
                            })
                            .sum::<u64>();
                        if self.selectors.len() == MAX_SELECTORS
                            || elements.saturating_mul(self.selector_cost) > MAX_SELECTOR_STEPS
                        {
                            return Err(TooComplex);
                        }
                        self.selectors.push(selector);
                        self.selector_rules.push(rule);
                        any = true;
                    }
                    None => self.skipped = true,
                }
            }
            if any {
                self.rule_bytes
                    .push(declaration_bytes(declarations.iter().copied()));
                self.rules.push(
                    declarations
                        .into_iter()
                        .map(|declaration| SheetDeclaration::new(source, declaration))
                        .collect::<Result<_, _>>()?,
                );
            } else {
                // Keep rule indices aligned with nothing to apply.
                self.rule_bytes.push(0);
                self.rules.push(Vec::new());
            }
        }
        Ok(())
    }

    /// The declarations that apply to every element, in cascade order
    /// (specificity, then source order), split into normal and important
    /// ones.
    ///
    /// # Errors
    ///
    /// [`TooComplex`] when matching would exceed the fixed budgets.
    fn match_all(
        &self,
        document: &Document<'_>,
        depth: u32,
    ) -> Result<FxHashMap<NodeId, Vec<SheetDeclaration>>, TooComplex> {
        let mut matched: FxHashMap<NodeId, Vec<SheetDeclaration>> = FxHashMap::default();
        if self.selectors.is_empty() {
            return Ok(matched);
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
        let mut remaining = MAX_CASCADE_BYTES;
        // Track the last element on which each queried class was seen.
        let mut class_nodes: FxHashMap<&str, Option<NodeId>> = self
            .selectors
            .iter()
            .flat_map(|selector| &selector.compounds)
            .flat_map(|(_, compound)| &compound.classes)
            .map(|class| (class.as_str(), None))
            .collect();
        for node in document.root().descendants().filter(Node::is_element) {
            // Pop levels until the parent is on top.
            let parent = node
                .parent()
                .filter(Node::is_element)
                .map(|parent| parent.id());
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
            let tag = node.tag_name().name();
            let id = node.attribute("id");
            let node_id = node.id();
            if !class_nodes.is_empty() {
                for class in node
                    .attribute("class")
                    .unwrap_or_default()
                    .split_ascii_whitespace()
                {
                    if let Some(last_seen) = class_nodes.get_mut(class) {
                        *last_seen = Some(node_id);
                    }
                }
            }
            let has_class = |class: &str| class_nodes.get(class) == Some(&Some(node_id));
            for (index, selector) in self.selectors.iter().enumerate() {
                if selector.compounds.len() == 1 {
                    if selector
                        .compounds
                        .first()
                        .is_some_and(|(_, compound)| compound.matches(tag, id, has_class))
                    {
                        hits.push((index, selector.specificity));
                    }
                    continue;
                }
                let (parent_matched, parent_any) =
                    parent_states.get(tracked_index).copied().unwrap_or((0, 0));
                let any = parent_any | parent_matched;
                let mut own = 0_u64;
                for (position, (combinator, compound)) in selector.compounds.iter().enumerate() {
                    let ready = match (position, combinator) {
                        (0, _) => true,
                        (_, Combinator::Descendant) => any & (1 << (position - 1)) != 0,
                        (_, Combinator::Child) => parent_matched & (1 << (position - 1)) != 0,
                    };
                    if ready && compound.matches(tag, id, has_class) {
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
                let rule = self.selector_rules[index];
                remaining = remaining
                    .checked_sub(self.rule_bytes[rule])
                    .ok_or(TooComplex)?;
                list.extend_from_slice(&self.rules[rule]);
            }
        }
        Ok(matched)
    }
}

pub(super) fn declaration_bytes<'a>(declarations: impl Iterator<Item = Declaration<'a>>) -> usize {
    declarations.fold(0_usize, |bytes, decl| {
        bytes.saturating_add(std::mem::size_of::<Declaration<'_>>() + decl.value.len())
    })
}

/// Parsing or applying CSS would exceed its fixed budgets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TooComplex;

impl From<TooComplex> for crate::error::Error {
    fn from(_: TooComplex) -> Self {
        Self::new(
            crate::error::ErrorCode::LimitExceeded,
            "the SVG exceeds the work limit for CSS selectors or declarations",
        )
    }
}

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
