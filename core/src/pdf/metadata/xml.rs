//! A small streaming XML writer for XMP packets and RELAX NG schemas.
//!
//! It lays out elements like `xmlwriter` 0.1, which it replaces: attributes
//! on the start tag, text and children each on their own line when indented,
//! and `/>` for elements without content. Unlike `xmlwriter`, it escapes
//! attribute values and text completely, in one place.

use std::borrow::Cow;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    /// Nothing written yet.
    Empty,
    /// The last start tag is still open for attributes.
    Attributes,
    /// Between nodes.
    Content,
}

struct Open {
    name: String,
    has_content: bool,
}

/// Writes elements, attributes and text, escaping values as it goes.
pub(super) struct XmlWriter {
    out: String,
    /// Spaces per nesting level; `None` writes everything on one line.
    indent: Option<usize>,
    state: State,
    open: Vec<Open>,
}

impl XmlWriter {
    pub(super) fn new(indent: Option<usize>) -> Self {
        Self {
            out: String::new(),
            indent,
            state: State::Empty,
            open: Vec::new(),
        }
    }

    /// Writes the XML declaration. Must come first.
    pub(super) fn declaration(&mut self) {
        debug_assert!(self.state == State::Empty, "the declaration comes first");
        self.out
            .push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>"#);
        self.state = State::Content;
    }

    pub(super) fn start_element(&mut self, name: &str) {
        self.start_node();
        self.out.push('<');
        self.out.push_str(name);
        self.open.push(Open {
            name: name.to_owned(),
            has_content: false,
        });
        self.state = State::Attributes;
    }

    /// Adds an attribute to the element just started.
    pub(super) fn attribute(&mut self, name: &str, value: &str) {
        debug_assert!(
            self.state == State::Attributes,
            "attributes follow start_element"
        );
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push_str("=\"");
        self.out.push_str(&escape(value, true));
        self.out.push('"');
    }

    /// Adds a text node to the current element.
    pub(super) fn text(&mut self, value: &str) {
        debug_assert!(!self.open.is_empty(), "text belongs in an element");
        self.start_node();
        self.out.push_str(&escape(value, false));
        self.state = State::Content;
    }

    pub(super) fn end_element(&mut self) {
        if let Some(element) = self.open.pop() {
            if element.has_content {
                self.new_line();
                self.indent(self.open.len());
                self.out.push_str("</");
                self.out.push_str(&element.name);
                self.out.push('>');
            } else {
                self.out.push_str("/>");
            }
        }
        self.state = State::Content;
    }

    /// Closes the open elements and returns the document.
    pub(super) fn finish(mut self) -> String {
        while !self.open.is_empty() {
            self.end_element();
        }
        self.new_line();
        self.out
    }

    /// Closes an open start tag and moves to the next node's line.
    fn start_node(&mut self) {
        if self.state == State::Attributes {
            if let Some(parent) = self.open.last_mut() {
                parent.has_content = true;
            }
            self.out.push('>');
            self.state = State::Content;
        }
        if self.state != State::Empty {
            self.new_line();
        }
        self.indent(self.open.len());
    }

    fn new_line(&mut self) {
        if self.indent.is_some() {
            self.out.push('\n');
        }
    }

    fn indent(&mut self, depth: usize) {
        if let Some(spaces) = self.indent {
            self.out.extend(std::iter::repeat_n(' ', depth * spaces));
        }
    }
}

/// Escapes markup characters, and in attribute values the quote and the
/// whitespace that attribute value normalization would turn into spaces.
/// Characters that XML 1.0 does not allow become U+FFFD.
fn escape(value: &str, attribute: bool) -> Cow<'_, str> {
    fn replacement(char: char, attribute: bool) -> Option<&'static str> {
        match char {
            '&' => Some("&amp;"),
            '<' => Some("&lt;"),
            '>' => Some("&gt;"),
            '"' if attribute => Some("&quot;"),
            '\t' if attribute => Some("&#x9;"),
            '\n' if attribute => Some("&#xA;"),
            '\r' => Some("&#xD;"),
            '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => {
                Some("\u{fffd}")
            }
            _ => None,
        }
    }

    let Some((first, _)) = value
        .char_indices()
        .find(|&(_, c)| replacement(c, attribute).is_some())
    else {
        return Cow::Borrowed(value);
    };

    let mut escaped = String::with_capacity(value.len() + 8);
    escaped.push_str(&value[..first]);
    for c in value[first..].chars() {
        match replacement(c, attribute) {
            Some(entity) => escaped.push_str(entity),
            None => escaped.push(c),
        }
    }
    Cow::Owned(escaped)
}
