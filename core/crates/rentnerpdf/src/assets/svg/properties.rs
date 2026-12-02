//! The SVG properties that make usvg build more than an element's own
//! content: references to masks, clip paths, filters, paint servers and
//! markers, read from attributes, `style` attributes and `<style>` sheets
//! the way usvg reads them (simplecss with the same selector matching).
//! Several candidate values of one property all count, so the result is an
//! upper bound of what usvg resolves.

use krilla_svg::usvg::roxmltree::{self, Node};
use simplecss::{AttributeOperator, DeclarationTokenizer, PseudoClass, SelectorToken, StyleSheet};

const XLINK: &str = "http://www.w3.org/1999/xlink";

/// The `<style>` sheets of a document, as usvg collects them.
pub(super) struct Styles<'a> {
    sheet: StyleSheet<'a>,
    /// Descendant combinators per rule: matching backtracks over the
    /// ancestors once per combinator.
    combinators: Vec<u32>,
}

impl<'a> Styles<'a> {
    pub(super) fn new(document: &'a roxmltree::Document<'a>) -> Self {
        let mut sheet = StyleSheet::new();
        for node in document
            .descendants()
            .filter(|node| node.has_tag_name("style"))
        {
            if !matches!(node.attribute("type"), None | Some("text/css")) {
                continue;
            }
            if let Some(text) = node.text() {
                sheet.parse_more(text);
            }
        }
        let combinators = sheet
            .rules
            .iter()
            .map(|rule| {
                let selector = rule.selector.to_string();
                let count = simplecss::SelectorTokenizer::from(selector.as_str())
                    .filter(|token| matches!(token, Ok(SelectorToken::DescendantCombinator)))
                    .count();
                u32::try_from(count).unwrap_or(u32::MAX)
            })
            .collect();
        Self { sheet, combinators }
    }

    /// The selector steps matching every rule against `elements` elements at
    /// most `depth` levels deep can take: a rule with `k` descendant
    /// combinators tries up to C(depth, k) ancestor chains per element.
    pub(super) fn matching_cost(&self, elements: u64, depth: u32) -> u64 {
        self.combinators
            .iter()
            .map(|&k| chains(depth, k).saturating_mul(elements))
            .fold(0, u64::saturating_add)
    }

    /// Every declaration of a rule, matched or not.
    pub(super) fn all_declarations(&self) -> impl Iterator<Item = (&'a str, &'a str)> + '_ {
        self.sheet
            .rules
            .iter()
            .flat_map(|rule| rule.declarations.iter())
            .map(|declaration| (declaration.name, declaration.value))
    }

    /// Adds the declarations of the rules that match `node` to `into`.
    fn matched(&self, node: Node<'_, '_>, into: &mut Vec<(&'a str, &'a str)>) {
        for rule in &self.sheet.rules {
            if rule.selector.matches(&XmlNode(node)) {
                into.extend(
                    rule.declarations
                        .iter()
                        .map(|declaration| (declaration.name, declaration.value)),
                );
            }
        }
    }
}

/// C(n, k), saturating.
fn chains(n: u32, k: u32) -> u64 {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut result: u64 = 1;
    for step in 0..u64::from(k) {
        result = result.saturating_mul(u64::from(n) - step) / (step + 1);
    }
    result
}

/// usvg's simplecss view of a roxmltree element.
struct XmlNode<'a, 'input>(Node<'a, 'input>);

impl simplecss::Element for XmlNode<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.0.parent_element().map(XmlNode)
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.0.prev_sibling_element().map(XmlNode)
    }

    fn has_local_name(&self, local_name: &str) -> bool {
        self.0.tag_name().name() == local_name
    }

    fn attribute_matches(&self, local_name: &str, operator: AttributeOperator<'_>) -> bool {
        self.0
            .attribute(local_name)
            .is_some_and(|value| operator.matches(value))
    }

    fn pseudo_class_matches(&self, class: PseudoClass<'_>) -> bool {
        matches!(class, PseudoClass::FirstChild) && self.0.prev_sibling_element().is_none()
    }
}

/// Every value an element may get for a presentation property: its
/// attributes (in no namespace), its `style` attribute and the matching
/// rules, as `(name, value)` pairs in no particular order.
pub(super) fn declarations<'n>(node: Node<'n, 'n>, styles: &Styles<'n>) -> Vec<(&'n str, &'n str)> {
    let mut declarations = own_declarations(node);
    styles.matched(node, &mut declarations);
    declarations
}

/// An element's attributes (in no namespace) and `style` declarations.
pub(super) fn own_declarations<'n>(node: Node<'n, 'n>) -> Vec<(&'n str, &'n str)> {
    let mut declarations: Vec<(&'n str, &'n str)> = node
        .attributes()
        .filter(|attribute| attribute.namespace().is_none())
        .map(|attribute| (attribute.name(), attribute.value()))
        .collect();
    if let Some(style) = node.attribute("style") {
        declarations.extend(
            DeclarationTokenizer::from(style)
                .map(|declaration| (declaration.name, declaration.value)),
        );
    }
    declarations
}

/// The ids every `url(#id)` in a property value names.
pub(super) fn urls(value: &str) -> impl Iterator<Item = &str> {
    value.match_indices("url(").filter_map(|(start, _)| {
        let rest = value.get(start + 4..)?;
        let inner = rest.get(..rest.find(')')?)?.trim();
        let inner = inner
            .strip_prefix(['"', '\''])
            .and_then(|inner| inner.strip_suffix(['"', '\'']))
            .unwrap_or(inner);
        Some(inner.trim().strip_prefix('#')?.trim())
    })
}

/// The id an element's `href` (or `xlink:href`) names.
pub(super) fn href<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.attribute((XLINK, "href"))
        .or_else(|| node.attribute("href"))?
        .trim()
        .strip_prefix('#')
        .map(str::trim)
}
