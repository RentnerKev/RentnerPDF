//! The structure of the XML against tables generated from the official XML
//! schemas: CII D16B as the XRechnung configuration has it and UBL 2.1
//! Invoice and CreditNote. The check walks the elements from the root and
//! compares their order and number, their attributes and the lexical form
//! of their values with the tables; it is no general XML Schema engine.
//! For the profiles that ZUGFeRD defines on newer CII versions, `newer`
//! names what those allow besides.

mod cii;
mod lexical;
mod newer;
mod schema;
mod ubl;
mod words;

#[cfg(test)]
mod tests;

use std::fmt::{self, Arguments};
use std::ops::Range;
use std::sync::OnceLock;

use crate::xml::Node;

use super::super::model::Syntax;
use super::decimal::{DIGITS, Decimal};
use super::finding::{Findings, Severity};
use schema::{Lexical, Model, Names, Particle, Particles, Schema};

pub(super) use lexical::date_minutes;
pub use newer::NewerElements;
pub(super) use newer::is_inside as is_newer;

const UNEXPECTED: &str = "XSD-UNEXPECTED";
const MISSING: &str = "XSD-MISSING";
const TOO_MANY: &str = "XSD-TOO-MANY";
const ATTRIBUTE: &str = "XSD-ATTRIBUTE";
const VALUE: &str = "XSD-VALUE";
const NAMESPACE: &str = "XSD-NAMESPACE";

const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// Checks the elements, attributes and values below and at `root`. With
/// `newer_cii`, elements of newer CII versions are no findings; the result
/// names those that were left out.
pub(super) fn check(
    root: Node<'_, '_>,
    syntax: Syntax,
    newer_cii: bool,
    findings: &mut Findings<'_>,
) -> NewerElements {
    static CII_NAMES: OnceLock<Names> = OnceLock::new();
    static UBL_NAMES: OnceLock<Names> = OnceLock::new();
    let (schema, names, root_type) = match syntax {
        Syntax::Cii => (&cii::SCHEMA, &CII_NAMES, cii::ROOT),
        Syntax::UblInvoice => (&ubl::SCHEMA, &UBL_NAMES, ubl::INVOICE),
        Syntax::UblCreditNote => (&ubl::SCHEMA, &UBL_NAMES, ubl::CREDIT_NOTE),
    };
    let mut walker = Walker {
        schema,
        names: names.get_or_init(|| schema.names()),
        findings,
        newer: newer_cii.then(NewerElements::default),
        children: Vec::new(),
    };
    // An explicit stack in document order: the reader's depth limit may be
    // raised.
    let mut pending = vec![(root, root_type)];
    while let Some((node, type_index)) = pending.pop() {
        if walker.findings.full() {
            break;
        }
        walker.element(node, type_index);
        pending.extend(walker.children.drain(..).rev());
    }
    walker.newer.unwrap_or_default()
}

/// The text of a value for a message, shortened.
fn quoted(text: &str) -> String {
    let text = text.trim_ascii();
    match text.char_indices().nth(40) {
        Some((end, _)) => format!("\"{}…\"", text.get(..end).unwrap_or_default()),
        None => format!("\"{text}\""),
    }
}

/// What a decimal element value must be beyond its lexical form, for
/// messages.
const SHORT_DECIMAL: &str = "a decimal number of up to 100 digits";
const _: () = assert!(DIGITS == 100, "SHORT_DECIMAL names the digits");

/// What a value must be, for messages.
fn kind(lexical: Lexical) -> &'static str {
    match lexical {
        Lexical::Text => "text",
        Lexical::Decimal => "a decimal number",
        Lexical::Date => "a date (YYYY-MM-DD)",
        Lexical::DateTime => "a date and time",
        Lexical::Time => "a time",
        Lexical::Boolean => "true, false, 1 or 0",
        Lexical::Base64 => "Base64",
        Lexical::Language => "a language code",
        Lexical::Code3 => "a code of one to three characters",
    }
}

struct Walker<'f, 'l, 'a, 'input> {
    schema: &'static Schema,
    names: &'static Names,
    findings: &'f mut Findings<'l>,
    /// The elements of newer CII versions so far, None where only the
    /// version of the tables counts.
    newer: Option<NewerElements>,
    /// The children of the current element with their types, to check
    /// next.
    children: Vec<(Node<'a, 'input>, u8)>,
}

impl<'a, 'input> Walker<'_, '_, 'a, 'input> {
    fn report(&mut self, rule: &'static str, node: Node<'_, '_>, message: Arguments<'_>) {
        if self.findings.full() {
            return;
        }
        self.findings
            .push_at(rule, Severity::Error, &[], node, None, fmt::format(message));
    }

    fn element(&mut self, node: Node<'a, 'input>, type_index: u8) {
        let schema = self.schema;
        let Some(ty) = schema.types.get(usize::from(type_index)) else {
            return;
        };
        self.attributes(node, ty.model, schema.attributes(ty));
        match ty.model {
            Model::Simple(lexical) => self.value(node, lexical),
            Model::Sequence => self.sequence(node, schema.particles(ty)),
            Model::Choice => self.choice(node, schema.particles(ty)),
            Model::Any => self.any(node),
        }
    }

    /// The attributes of an element against those of its type; elements
    /// have attributes only with a value.
    fn attributes(&mut self, node: Node<'a, 'input>, model: Model, declared: &[schema::Attribute]) {
        let declared = if matches!(model, Model::Simple(_)) {
            declared
        } else {
            &[]
        };
        let schema = self.schema;
        for attribute in node.attributes() {
            let name = attribute.name();
            let found = match attribute.namespace() {
                None => declared.iter().find(|declared| {
                    schema.attribute_names.get(usize::from(declared.name)) == Some(&name)
                }),
                // The locations of schemas may be given anywhere.
                Some(XSI) if matches!(name, "schemaLocation" | "noNamespaceSchemaLocation") => {
                    continue;
                }
                Some(_) => None,
            };
            let Some(declared) = found else {
                let name = match attribute.namespace() {
                    None => name.to_owned(),
                    Some(XML) => format!("xml:{name}"),
                    Some(XSI) => format!("xsi:{name}"),
                    Some(uri) => format!("{name} ({uri})"),
                };
                let element = node.qualified_name();
                self.report(
                    ATTRIBUTE,
                    node,
                    format_args!("{element} may not have the attribute {name}"),
                );
                continue;
            };
            let value = attribute.value();
            if !lexical::is_valid(declared.lexical, value) {
                self.report(
                    VALUE,
                    node,
                    format_args!(
                        "The attribute {name} of {} is not {}: {}",
                        node.qualified_name(),
                        kind(declared.lexical),
                        quoted(value)
                    ),
                );
            } else if let Some(fixed) = declared.fixed.checked_sub(1)
                && let Some(&fixed) = schema.fixed.get(usize::from(fixed))
                && !collapsed_equals(value, fixed)
            {
                self.report(
                    VALUE,
                    node,
                    format_args!(
                        "The attribute {name} of {} must be {fixed}",
                        node.qualified_name()
                    ),
                );
            }
        }
        for declared in declared.iter().filter(|declared| declared.required) {
            let Some(&name) = schema.attribute_names.get(usize::from(declared.name)) else {
                continue;
            };
            let present = node
                .attributes()
                .any(|attribute| attribute.namespace().is_none() && attribute.name() == name);
            if !present {
                self.report(
                    ATTRIBUTE,
                    node,
                    format_args!("{} lacks the attribute {name}", node.qualified_name()),
                );
            }
        }
    }

    /// The text of an element with a value: no elements and the lexical
    /// form of its type.
    fn value(&mut self, node: Node<'a, 'input>, lexical: Lexical) {
        if node.children().any(|child| child.is_element()) {
            self.report(
                UNEXPECTED,
                node,
                format_args!("{} may not contain elements", node.qualified_name()),
            );
            return;
        }
        let text = node.own_text();
        let expected = if !lexical::is_valid(lexical, &text) {
            kind(lexical)
        } else if matches!(lexical, Lexical::Decimal) && Decimal::parse(&text).is_none() {
            // The rules compute decimals of up to DIGITS digits; a longer
            // one fails here, so that no rule passes on a number it cannot
            // compute.
            SHORT_DECIMAL
        } else {
            return;
        };
        self.report(
            VALUE,
            node,
            format_args!(
                "{} is not {expected}: {}",
                node.qualified_name(),
                quoted(&text)
            ),
        );
    }

    /// The child elements of an element with elements only; reports text
    /// other than white space once.
    fn child_elements(
        &mut self,
        node: Node<'a, 'input>,
    ) -> impl Iterator<Item = Node<'a, 'input>> + use<'a, 'input> {
        let text = node.children().any(|child| {
            child.is_text()
                && child
                    .text()
                    .is_some_and(|text| !text.trim_ascii().is_empty())
        });
        if text {
            self.report(
                UNEXPECTED,
                node,
                format_args!("{} may not contain text", node.qualified_name()),
            );
        }
        node.children().filter(Node::is_element)
    }

    /// The first particle in `range` with the element's local name, and
    /// whether the namespace matches too.
    fn find(
        &self,
        particles: Particles,
        range: Range<usize>,
        node: Node<'a, 'input>,
    ) -> Option<(usize, Particle, bool)> {
        let name = node.tag_name();
        let namespace = self.schema.namespace(name.namespace());
        range.into_iter().find_map(|index| {
            let particle = self.schema.particle(particles, index)?;
            let exact = self
                .names
                .matches(particle.element, namespace, name.name())?;
            Some((index, particle, exact))
        })
    }

    /// Checks a child of the particle's element next; reports a wrong
    /// namespace.
    fn accept(&mut self, child: Node<'a, 'input>, particle: Particle, exact: bool) {
        if !exact {
            let expected = self.schema.qualified_name(particle.element);
            self.report(
                NAMESPACE,
                child,
                format_args!(
                    "{} has the wrong namespace: expected {expected}",
                    child.qualified_name()
                ),
            );
        }
        if let Some(type_index) = self.schema.type_of(particle.element) {
            self.children.push((child, type_index));
        }
    }

    /// The particles that a child element matches, as bits; the generator
    /// allows at most 128 particles.
    fn present(&self, node: Node<'a, 'input>, particles: Particles) -> [u64; 2] {
        let mut bits = [0; 2];
        for child in node.children().filter(Node::is_element) {
            if let Some((index, ..)) = self.find(particles, 0..particles.len, child)
                && let Some(word) = bits.get_mut(index / 64)
            {
                *word |= 1 << (index % 64);
            }
        }
        bits
    }

    /// Reports the required particles in `range` that no child matches;
    /// those that a child matches out of order are reported there.
    fn missing(
        &mut self,
        node: Node<'a, 'input>,
        particles: Particles,
        range: Range<usize>,
        present: &mut Option<[u64; 2]>,
    ) {
        for index in range {
            let Some(particle) = self.schema.particle(particles, index) else {
                break;
            };
            if !particle.required {
                continue;
            }
            let bits = *present.get_or_insert_with(|| self.present(node, particles));
            if bits
                .get(index / 64)
                .is_some_and(|word| word >> (index % 64) & 1 != 0)
            {
                continue;
            }
            let name = self.schema.qualified_name(particle.element);
            if self.newer.is_some() && newer::is_optional(&name) {
                continue;
            }
            self.report(
                MISSING,
                node,
                format_args!("{} lacks {name}", node.qualified_name()),
            );
        }
    }

    /// Child elements in the order of the particles, each as often as it
    /// may occur. The schemas are deterministic: a child belongs to the
    /// first particle with its name from the current one on.
    fn sequence(&mut self, node: Node<'a, 'input>, particles: Particles) {
        let mut position = 0;
        let mut count = 0usize;
        let mut present = None;
        for child in self.child_elements(node) {
            if self.findings.full() {
                return;
            }
            let current = self.find(particles, position..position + 1, child);
            if let Some((_, particle, exact)) = current
                && (count == 0
                    || particle.unbounded
                    || self.newer.is_some() && newer::may_repeat(child))
            {
                count += 1;
                self.accept(child, particle, exact);
            } else if let Some((index, particle, exact)) =
                self.find(particles, position + 1..particles.len, child)
            {
                let skipped = if count == 0 { position } else { position + 1 };
                self.missing(node, particles, skipped..index, &mut present);
                position = index;
                count = 1;
                self.accept(child, particle, exact);
            } else if let Some((_, particle, _)) = current {
                let name = self.schema.qualified_name(particle.element);
                self.report(
                    TOO_MANY,
                    child,
                    format_args!("{name} may occur only once in {}", node.qualified_name()),
                );
                self.accept(child, particle, true);
            } else if let Some((_, particle, _)) = self.find(particles, 0..position, child) {
                let later = self
                    .schema
                    .particle(particles, position)
                    .map(|later| self.schema.qualified_name(later.element))
                    .unwrap_or_default();
                self.report(
                    UNEXPECTED,
                    child,
                    format_args!("{} must come before {later}", child.qualified_name()),
                );
                self.accept(child, particle, true);
            } else {
                self.not_allowed(node, child);
            }
        }
        let rest = if count == 0 { position } else { position + 1 };
        self.missing(node, particles, rest..particles.len, &mut present);
    }

    fn not_allowed(&mut self, node: Node<'a, 'input>, child: Node<'a, 'input>) {
        if self.newer.as_mut().is_some_and(|newer| newer.add(child)) {
            return;
        }
        self.report(
            UNEXPECTED,
            child,
            format_args!(
                "{} is not allowed in {}",
                child.qualified_name(),
                node.qualified_name()
            ),
        );
    }

    /// Exactly one child element of the particles.
    fn choice(&mut self, node: Node<'a, 'input>, particles: Particles) {
        let mut chosen = false;
        for child in self.child_elements(node) {
            let Some((_, particle, exact)) = self.find(particles, 0..particles.len, child) else {
                self.not_allowed(node, child);
                continue;
            };
            if chosen {
                let names = self.schema.alternatives(particles);
                self.report(
                    TOO_MANY,
                    child,
                    format_args!("{} may contain only one of {names}", node.qualified_name()),
                );
            }
            chosen = true;
            self.accept(child, particle, exact);
        }
        if !chosen {
            let names = self.schema.alternatives(particles);
            self.report(
                MISSING,
                node,
                format_args!("{} lacks {names}", node.qualified_name()),
            );
        }
    }

    /// Exactly one child element of another namespace, which is not
    /// checked.
    fn any(&mut self, node: Node<'a, 'input>) {
        let namespace = node.tag_name().namespace();
        let mut seen = false;
        for child in self.child_elements(node) {
            if seen {
                self.report(
                    TOO_MANY,
                    child,
                    format_args!("{} may contain only one element", node.qualified_name()),
                );
                continue;
            }
            seen = true;
            let other = child.tag_name().namespace();
            if other.is_none() || other == namespace {
                self.not_allowed(node, child);
            }
        }
        if !seen {
            self.report(
                MISSING,
                node,
                format_args!(
                    "{} lacks an element of another namespace",
                    node.qualified_name()
                ),
            );
        }
    }
}

/// True when `value` with collapsed white space is `fixed`.
fn collapsed_equals(value: &str, fixed: &str) -> bool {
    let mut words = value.split_ascii_whitespace();
    let mut expected = fixed.split(' ');
    loop {
        match (words.next(), expected.next()) {
            (None, None) => return true,
            (Some(word), Some(fixed)) if word == fixed => {}
            _ => return false,
        }
    }
}
