//! Bounded XML tree reader for SVG. Element nesting uses an explicit stack.

mod document;
mod tokenizer;
mod value;

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::fmt;

pub(super) use document::{Document, Node, NodeId};

use document::{AttributeData, Kind};
use tokenizer::{Name, SpannedToken, SyntaxError, Token, Tokenizer, is_xml_space};
use value::{ValueKind, normalize};

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";
const MAX_NAMESPACES: usize = u16::MAX as usize + 1;

pub(super) struct Limits {
    pub(super) nodes: usize,
    pub(super) elements: usize,
    pub(super) depth: usize,
}

#[derive(Debug)]
pub(super) enum Error {
    Invalid { offset: usize, reason: &'static str },
    NodeLimit,
    ElementLimit,
    DepthLimit,
}

impl Error {
    fn invalid(offset: usize, reason: &'static str) -> Self {
        Self::Invalid { offset, reason }
    }
}

impl From<SyntaxError> for Error {
    fn from(error: SyntaxError) -> Self {
        Self::invalid(error.offset, error.message)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Invalid { offset, reason } => write!(formatter, "{reason} at byte {offset}"),
            Self::NodeLimit => formatter.write_str("XML node limit exceeded"),
            Self::ElementLimit => formatter.write_str("XML element limit exceeded"),
            Self::DepthLimit => formatter.write_str("XML nesting limit exceeded"),
        }
    }
}

pub(super) fn parse(input: &str, limits: Limits) -> Result<Document<'_>, Error> {
    let mut tokenizer = Tokenizer::new(input);
    let mut builder = Builder::new(limits);
    while let Some(token) = tokenizer.next()? {
        builder.token(token)?;
    }
    builder.finish(input.len())
}

struct Frame<'input> {
    name: Name<'input>,
    node: NodeId,
    namespace_mark: usize,
}

struct Attribute<'input> {
    name: Name<'input>,
    value: &'input str,
    offset: usize,
    value_offset: usize,
}

struct Builder<'input> {
    limits: Limits,
    document: Document<'input>,
    open: Vec<Frame<'input>>,
    pending: Option<(Name<'input>, usize)>,
    attributes: Vec<Attribute<'input>>,
    attribute_names: HashSet<(Option<usize>, &'input str)>,
    namespaces: Namespaces<'input>,
}

impl<'input> Builder<'input> {
    fn new(limits: Limits) -> Self {
        let mut document = Document::new();
        document.namespaces.push(Cow::Borrowed(XML_NS));
        Self {
            limits,
            document,
            open: Vec::new(),
            pending: None,
            attributes: Vec::new(),
            attribute_names: HashSet::new(),
            namespaces: Namespaces {
                bindings: HashMap::from([("xml", 0)]),
                uri_indices: HashMap::from([(Cow::Borrowed(XML_NS), 0)]),
                known_bindings: HashSet::from([("xml", 0)]),
                changes: Vec::new(),
            },
        }
    }

    fn token(&mut self, SpannedToken { offset, token }: SpannedToken<'input>) -> Result<(), Error> {
        match token {
            Token::Start(name) => {
                if self.open.is_empty() && self.document.elements != 0 {
                    return Err(Error::invalid(offset, "multiple XML root elements"));
                }
                if name.prefix == Some("xmlns") {
                    return Err(Error::invalid(offset, "reserved xmlns element prefix"));
                }
                self.pending = Some((name, offset));
            }
            Token::Attribute {
                name,
                value,
                value_offset,
            } => {
                self.attributes.push(Attribute {
                    name,
                    value,
                    offset,
                    value_offset,
                });
            }
            Token::OpenEnd { empty } => self.open_element(empty, offset)?,
            Token::End(name) => self.close_element(name, offset)?,
            Token::Text(text) if self.open.is_empty() && text.chars().all(is_xml_space) => {}
            Token::Text(_) | Token::Cdata(_) if self.open.is_empty() => {
                return Err(Error::invalid(offset, "text outside the XML root element"));
            }
            Token::Text(text) => {
                self.append(Kind::Text(normalize(text, ValueKind::Text, offset)?))?;
            }
            Token::Cdata(text) => {
                self.append(Kind::Text(normalize(text, ValueKind::Cdata, offset + 9)?))?;
            }
            Token::Pi(target) => {
                self.append(Kind::Pi(target))?;
            }
            Token::Comment => {
                self.append(Kind::Comment)?;
            }
        }
        Ok(())
    }

    fn append(&mut self, kind: Kind<'input>) -> Result<NodeId, Error> {
        let parent = self.open.last().map_or(NodeId::ROOT, |frame| frame.node);
        self.document
            .append(parent, kind, self.limits.nodes)
            .ok_or(Error::NodeLimit)
    }

    fn open_element(&mut self, empty: bool, offset: usize) -> Result<(), Error> {
        let (name, start) = self
            .pending
            .take()
            .ok_or_else(|| Error::invalid(offset, "missing XML start tag"))?;
        let namespace_mark = self.namespaces.changes.len();
        let mut declarations = HashSet::new();
        // Declarations apply to every name in the tag, regardless of order.
        for attribute in &self.attributes {
            if let Some(prefix) = declaration(attribute.name) {
                if !declarations.insert(prefix) {
                    return Err(Error::invalid(attribute.offset, "duplicate XML namespace"));
                }
                let uri = normalize(
                    attribute.value,
                    ValueKind::Attribute,
                    attribute.value_offset,
                )?;
                self.namespaces.bind(
                    prefix,
                    uri,
                    &mut self.document.namespaces,
                    attribute.offset,
                )?;
            }
        }
        let namespace = self.namespaces.resolve(name.prefix, start)?;
        let first = self.document.attributes.len();
        self.attribute_names.clear();
        for attribute in self.attributes.drain(..) {
            if declaration(attribute.name).is_some() {
                continue;
            }
            // Unprefixed attributes never take the element's default namespace.
            let namespace = match attribute.name.prefix {
                None => None,
                prefix => self.namespaces.resolve(prefix, attribute.offset)?,
            };
            if !self
                .attribute_names
                .insert((namespace, attribute.name.local))
            {
                return Err(Error::invalid(attribute.offset, "duplicate XML attribute"));
            }
            let value = normalize(
                attribute.value,
                ValueKind::Attribute,
                attribute.value_offset,
            )?;
            self.document.attributes.push(AttributeData {
                namespace,
                local: attribute.name.local,
                value,
            });
        }

        let depth = self.open.len() + 1;
        if depth > self.limits.depth {
            return Err(Error::DepthLimit);
        }
        if self.document.elements >= self.limits.elements {
            return Err(Error::ElementLimit);
        }
        let node = self.append(Kind::Element {
            local: name.local,
            namespace,
            attributes: first..self.document.attributes.len(),
        })?;
        self.document.elements += 1;
        self.document.max_depth = self.document.max_depth.max(depth);
        if empty {
            self.namespaces.restore(namespace_mark);
        } else {
            self.open.push(Frame {
                name,
                node,
                namespace_mark,
            });
        }
        Ok(())
    }

    fn close_element(&mut self, name: Name<'_>, offset: usize) -> Result<(), Error> {
        let frame = self
            .open
            .pop()
            .ok_or_else(|| Error::invalid(offset, "unexpected XML end tag"))?;
        if frame.name != name {
            return Err(Error::invalid(offset, "mismatched XML end tag"));
        }
        self.document.close_element(frame.node);
        self.namespaces.restore(frame.namespace_mark);
        Ok(())
    }

    fn finish(mut self, end: usize) -> Result<Document<'input>, Error> {
        if self.pending.is_some() || !self.open.is_empty() {
            return Err(Error::invalid(end, "unclosed XML element"));
        }
        if self.document.elements == 0 {
            return Err(Error::invalid(end, "missing XML root element"));
        }
        self.document.close_element(NodeId::ROOT);
        Ok(self.document)
    }
}

fn declaration(name: Name<'_>) -> Option<&str> {
    match (name.prefix, name.local) {
        (None, "xmlns") => Some(""),
        (Some("xmlns"), prefix) => Some(prefix),
        _ => None,
    }
}

struct Namespaces<'input> {
    bindings: HashMap<&'input str, usize>,
    uri_indices: HashMap<Cow<'input, str>, usize>,
    known_bindings: HashSet<(&'input str, usize)>,
    changes: Vec<(&'input str, Option<usize>)>,
}

impl<'input> Namespaces<'input> {
    fn bind(
        &mut self,
        prefix: &'input str,
        uri: Cow<'input, str>,
        uris: &mut Vec<Cow<'input, str>>,
        offset: usize,
    ) -> Result<(), Error> {
        if prefix == "xmlns" || uri == XMLNS_NS || ((prefix == "xml") != (uri == XML_NS)) {
            return Err(Error::invalid(
                offset,
                "invalid binding of a reserved XML namespace",
            ));
        }
        // Aliases share a URI index so attribute matching only hashes each
        // namespace's bytes where a declaration appears in the input.
        let index = match self.uri_indices.entry(uri) {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => {
                let index = uris.len();
                uris.push(entry.key().clone());
                entry.insert(index);
                index
            }
        };
        if self.known_bindings.insert((prefix, index)) && self.known_bindings.len() > MAX_NAMESPACES
        {
            return Err(Error::invalid(
                offset,
                "too many distinct XML namespace bindings",
            ));
        }
        let prior = self.bindings.insert(prefix, index);
        self.changes.push((prefix, prior));
        Ok(())
    }

    fn restore(&mut self, mark: usize) {
        for (prefix, prior) in self.changes.drain(mark..).rev() {
            if let Some(index) = prior {
                self.bindings.insert(prefix, index);
            } else {
                self.bindings.remove(prefix);
            }
        }
    }

    fn resolve(&self, prefix: Option<&str>, offset: usize) -> Result<Option<usize>, Error> {
        let index = self.bindings.get(prefix.unwrap_or("")).copied();
        if prefix.is_some() && index.is_none() {
            return Err(Error::invalid(offset, "undeclared XML namespace prefix"));
        }
        Ok(index)
    }
}
