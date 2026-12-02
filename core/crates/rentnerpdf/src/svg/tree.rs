//! The parsed SVG as the converter reads it: elements by id, the `<style>`
//! rules matched per element and the cascaded style of an element.

use std::collections::HashMap;
use std::rc::Rc;

use roxmltree::{Document, Node, NodeId};

use super::css::{self, Declaration};
use super::style::{self, Style};

pub(super) const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

pub(super) struct Tree<'a, 'input> {
    pub(super) document: &'a Document<'input>,
    /// Elements by `id`; the first in document order wins.
    ids: HashMap<&'a str, Node<'a, 'input>>,
    /// Sheet declarations per element, in cascade order.
    matches: HashMap<NodeId, Vec<Declaration<'a>>>,
    /// Styles of elements where they are defined (referenced content).
    defined: std::cell::RefCell<HashMap<NodeId, Rc<Style>>>,
}

impl<'a, 'input> Tree<'a, 'input> {
    pub(super) fn new(
        document: &'a Document<'input>,
        matches: HashMap<NodeId, Vec<Declaration<'a>>>,
    ) -> Self {
        let mut ids = HashMap::new();
        for node in document.descendants().filter(Node::is_element) {
            if let Some(id) = node.attribute("id") {
                ids.entry(id).or_insert(node);
            }
        }
        Self {
            document,
            ids,
            matches,
            defined: std::cell::RefCell::new(HashMap::new()),
        }
    }

    pub(super) fn element(&self, id: &str) -> Option<Node<'a, 'input>> {
        self.ids.get(id).copied()
    }

    /// The style of `node` as a child of `parent`.
    pub(super) fn style(&self, node: Node<'_, '_>, parent: &Style) -> Style {
        let stripped;
        let inline = match node.attribute("style") {
            Some(text) => {
                stripped = css::strip_comments(text);
                css::declarations(&stripped)
            }
            None => Vec::new(),
        };
        let attributes = node
            .attributes()
            .filter(|attribute| {
                attribute.namespace().is_none() && style::is_presentation_attribute(attribute.name())
            })
            .map(|attribute| (attribute.name(), attribute.value()));
        let sheet = self
            .matches
            .get(&node.id())
            .map_or(&[][..], Vec::as_slice);
        let mut style = Style::cascade(parent, style::ordered(attributes, sheet, &inline));
        match node.attribute((XML_NS, "space")) {
            Some("preserve") => style.preserve_space = true,
            Some("default") => style.preserve_space = false,
            _ => {}
        }
        style
    }

    /// The style of `node` where it is defined: inherited from its own
    /// ancestors, as the content of clip paths and gradient stops is.
    pub(super) fn defined_style(&self, node: Node<'a, 'input>) -> Rc<Style> {
        if let Some(style) = self.defined.borrow().get(&node.id()) {
            return Rc::clone(style);
        }
        // Ancestors without a cached style, nearest first.
        let mut chain = Vec::new();
        let mut base = Rc::new(Style::default());
        for ancestor in node.ancestors().filter(Node::is_element) {
            if let Some(style) = self.defined.borrow().get(&ancestor.id()) {
                base = Rc::clone(style);
                break;
            }
            chain.push(ancestor);
        }
        for element in chain.into_iter().rev() {
            let style = Rc::new(self.style(element, &base));
            self.defined
                .borrow_mut()
                .insert(element.id(), Rc::clone(&style));
            base = style;
        }
        base
    }
}

/// Whether `node` is an element in the SVG namespace.
pub(super) fn is_svg(node: Node<'_, '_>) -> bool {
    node.is_element() && node.tag_name().namespace() == Some(SVG_NS)
}

/// The target of `href` or `xlink:href`.
pub(super) fn href<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.attribute("href")
        .or_else(|| node.attribute((XLINK_NS, "href")))
        .map(str::trim)
}

/// `#id` of a local reference.
pub(super) fn local_id(href: &str) -> Option<&str> {
    href.strip_prefix('#').filter(|id| !id.is_empty())
}
