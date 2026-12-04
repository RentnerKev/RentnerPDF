//! The parsed SVG as the converter reads it: elements by id, the `<style>`
//! rules matched per element and the cascaded style of an element.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use roxmltree::{Document, Node, NodeId};

use super::color::Color;
use super::css::{self, Declaration};
use super::style::{self, Style};
use crate::error::Error;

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
    defined: RefCell<HashMap<NodeId, Rc<Style>>>,
    /// Bounds applying declarations again when instances share the same source.
    cascade_bytes: Cell<usize>,
    initial_color: Color,
}

impl<'a, 'input> Tree<'a, 'input> {
    pub(super) fn new(
        document: &'a Document<'input>,
        matches: HashMap<NodeId, Vec<Declaration<'a>>>,
        initial_color: Color,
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
            defined: RefCell::new(HashMap::new()),
            cascade_bytes: Cell::new(css::MAX_CASCADE_BYTES),
            initial_color,
        }
    }

    pub(super) fn element(&self, id: &str) -> Option<Node<'a, 'input>> {
        self.ids.get(id).copied()
    }

    /// The style of `node` as a child of `parent`.
    pub(super) fn style(&self, node: Node<'_, '_>, parent: &Style) -> Result<Style, Error> {
        let stripped;
        let inline = match node.attribute("style") {
            Some(text) => {
                self.charge_cascade(text.len())?;
                stripped = css::strip_comments(text);
                css::declarations(&stripped)
            }
            None => Vec::new(),
        };
        let attributes = node
            .attributes()
            .filter(|attribute| {
                attribute.namespace().is_none()
                    && style::is_presentation_attribute(attribute.name())
            })
            .map(|attribute| (attribute.name(), attribute.value()));
        let sheet = self.matches.get(&node.id()).map_or(&[][..], Vec::as_slice);
        self.charge_cascade(css::declaration_bytes(sheet))?;
        let mut style = parent.child();
        for (name, value) in style::ordered(attributes, sheet, &inline) {
            self.charge_cascade(value.len())?;
            style.apply(parent, name, value.trim());
        }
        match node.attribute((XML_NS, "space")) {
            Some("preserve") => style.preserve_space = true,
            Some("default") => style.preserve_space = false,
            _ => {}
        }
        Ok(style)
    }

    fn charge_cascade(&self, bytes: usize) -> Result<(), css::TooComplex> {
        let remaining = self
            .cascade_bytes
            .get()
            .checked_sub(bytes)
            .ok_or(css::TooComplex)?;
        self.cascade_bytes.set(remaining);
        Ok(())
    }

    /// The style of `node` where it is defined: inherited from its own
    /// ancestors, as the content of clip paths and gradient stops is.
    pub(super) fn defined_style(&self, node: Node<'a, 'input>) -> Result<Rc<Style>, Error> {
        if let Some(style) = self.defined.borrow().get(&node.id()) {
            return Ok(Rc::clone(style));
        }
        // Ancestors without a cached style, nearest first.
        let mut chain = Vec::new();
        let mut base = Rc::new(Style {
            color: self.initial_color,
            ..Style::default()
        });
        for ancestor in node.ancestors().filter(Node::is_element) {
            if let Some(style) = self.defined.borrow().get(&ancestor.id()) {
                base = Rc::clone(style);
                break;
            }
            chain.push(ancestor);
        }
        for element in chain.into_iter().rev() {
            let style = Rc::new(self.style(element, &base)?);
            self.defined
                .borrow_mut()
                .insert(element.id(), Rc::clone(&style));
            base = style;
        }
        Ok(base)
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
