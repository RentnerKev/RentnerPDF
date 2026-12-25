//! Queries on the elements of an invoice.

use crate::invoice::query::{local_name, matches};
use crate::xml::Node;

/// True if the element has the qualified name of a step, or of one of its
/// alternatives.
pub(super) fn is(node: Node<'_, '_>, step: &str) -> bool {
    match step.split_once('|') {
        Some((name, rest)) => matches(node, name) || is(node, rest),
        None => matches(node, step),
    }
}

/// The children named by a step of a path.
fn children<'a, 'input>(
    parent: Node<'a, 'input>,
    step: &str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    // Most steps have no alternatives: look for them once.
    let single = !step.contains('|');
    parent.children().filter(move |child| {
        if single {
            matches(*child, step)
        } else {
            is(*child, step)
        }
    })
}

/// The elements along a path from `start`, through every branch; the
/// start itself for an empty path. Inlined into its many callers, it would
/// make the WebAssembly module larger.
#[inline(never)]
pub(super) fn reach<'a, 'input>(start: Node<'a, 'input>, path: &str) -> Vec<Node<'a, 'input>> {
    let mut found = Vec::new();
    any(start, path, &mut |node| {
        found.push(node);
        false
    });
    found
}

/// True if the ancestors of the element end in the path.
fn ends_in(node: Node<'_, '_>, path: &str) -> bool {
    let mut current = Some(node);
    for step in path.rsplit('/') {
        match current {
            Some(element) if is(element, step) => current = element.parent(),
            _ => return false,
        }
    }
    true
}

/// Every element of the document whose ancestors end in the path.
pub(super) fn anywhere<'a, 'input>(root: Node<'a, 'input>, path: &str) -> Vec<Node<'a, 'input>> {
    let last = path.rsplit('/').next().unwrap_or(path);
    root.candidates(&mut last.split('|').map(local_name))
        .filter(|node| ends_in(*node, path))
        .collect()
}

/// The white space of XML, which `normalize-space` collapses.
fn is_space(character: char) -> bool {
    std::matches!(character, ' ' | '\t' | '\n' | '\r')
}

/// The text as `normalize-space` of XPath returns it.
pub(super) fn normalized(text: &str) -> String {
    text.split(is_space)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn has_text(element: Node<'_, '_>) -> bool {
    !element.own_text().chars().all(is_space)
}

/// The value of an attribute without a prefix, as written.
pub(super) fn attribute<'a>(element: Node<'a, '_>, name: &str) -> Option<&'a str> {
    element
        .attributes()
        .find(|attribute| attribute.namespace().is_none() && attribute.name() == name)
        .map(|attribute| attribute.value())
}

/// True if an element along a path from `start` passes the test: like
/// [`reach`], but it stops at the first one.
pub(super) fn any<'a, 'input>(
    start: Node<'a, 'input>,
    path: &str,
    test: &mut dyn FnMut(Node<'a, 'input>) -> bool,
) -> bool {
    if path.is_empty() {
        return test(start);
    }
    let (step, rest) = path.split_once('/').unwrap_or((path, ""));
    children(start, step).any(|child| any(child, rest, test))
}
