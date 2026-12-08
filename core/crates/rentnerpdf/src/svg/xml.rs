//! Bounded XML tree reader for SVG. Element nesting uses an explicit stack.

mod document;
mod tokenizer;
mod value;

#[cfg(test)]
mod tests;

use std::borrow::{Borrow, Cow};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::Hash;
use std::num::NonZeroU16;

use foldhash::fast::RandomState;

pub(super) use document::{Document, Node, NodeId};

use document::{AttributeData, DocumentData, Kind, Value};
use tokenizer::{Name, SpannedToken, SyntaxError, Token, Tokenizer, is_xml_space};
use value::{RawValue, ValueKind, normalize};

fn source_range(source: &str, text: &str, offset: usize) -> Result<std::ops::Range<usize>, Error> {
    super::source_range(source, text)
        .ok_or_else(|| Error::invalid(offset, "invalid XML source range"))
}

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";
const MAX_NAMESPACES: usize = u16::MAX as usize + 1;
const LINEAR_LIMIT: usize = 16;
const XML_NAMESPACE_ID: NonZeroU16 = NonZeroU16::MIN;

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

pub(super) fn parse<'input>(
    input: impl Into<Cow<'input, str>>,
    limits: Limits,
) -> Result<Document<'input>, Error> {
    let input = input.into();
    let mut tokenizer = Tokenizer::new(&input);
    let mut builder = Builder::new(&input, limits);
    while let Some(token) = tokenizer.next()? {
        builder.token(token)?;
    }
    let data = builder.finish()?;
    Ok(Document::new(input, data))
}

struct Frame<'input> {
    name: Name<'input>,
    node: NodeId,
    namespace_mark: usize,
}

struct Attribute<'input> {
    name: Name<'input>,
    value: RawValue<'input>,
    offset: usize,
}

struct Builder<'input> {
    limits: Limits,
    input: &'input str,
    document: DocumentData,
    open: Vec<Frame<'input>>,
    pending: Option<(Name<'input>, usize)>,
    attributes: Vec<Attribute<'input>>,
    declarations: Vec<(&'input str, Attribute<'input>)>,
    attribute_names: HashSet<(Option<NonZeroU16>, &'input str), RandomState>,
    namespaces: Namespaces<'input>,
}

impl<'input> Builder<'input> {
    fn new(input: &'input str, limits: Limits) -> Self {
        Self {
            limits,
            input,
            document: DocumentData::new(),
            open: Vec::new(),
            pending: None,
            attributes: Vec::new(),
            declarations: Vec::new(),
            attribute_names: HashSet::default(),
            namespaces: Namespaces::new(),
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
            Token::Attribute { name, value } => {
                let attribute = Attribute {
                    name,
                    value,
                    offset,
                };
                if let Some(prefix) = declaration(name) {
                    self.declarations.push((prefix, attribute));
                } else {
                    self.attributes.push(attribute);
                }
            }
            Token::OpenEnd { empty } => self.open_element(empty, offset)?,
            Token::End(name) => self.close_element(name, offset)?,
            Token::Text(text) if self.open.is_empty() && text.raw.bytes().all(is_xml_space) => {}
            Token::Text(_) | Token::Cdata(_) if self.open.is_empty() => {
                return Err(Error::invalid(offset, "text outside the XML root element"));
            }
            Token::Text(text) => {
                let value = normalize(text, ValueKind::Text)?;
                self.append(Kind::Text(Value::from_normalized(
                    self.input, value, offset,
                )?))?;
            }
            Token::Cdata(text) => {
                let value = normalize(text, ValueKind::Cdata)?;
                self.append(Kind::Text(Value::from_normalized(
                    self.input, value, offset,
                )?))?;
            }
            Token::Pi(target) => {
                self.append(Kind::Pi(source_range(self.input, target, offset)?))?;
            }
            Token::Comment => {
                self.append(Kind::Comment)?;
            }
        }
        Ok(())
    }

    fn append(&mut self, kind: Kind) -> Result<NodeId, Error> {
        let parent = self.open.last().map_or(NodeId::ROOT, |frame| frame.node);
        self.document
            .append(self.input, parent, kind, self.limits.nodes)
            .ok_or(Error::NodeLimit)
    }

    fn open_element(&mut self, empty: bool, offset: usize) -> Result<(), Error> {
        let (name, start) = self
            .pending
            .take()
            .ok_or_else(|| Error::invalid(offset, "missing XML start tag"))?;
        let namespace_mark = self.namespaces.changes.len();
        // Declarations apply to every name in the tag, regardless of order.
        for (prefix, attribute) in self.declarations.drain(..) {
            self.namespaces.bind(
                prefix,
                attribute,
                namespace_mark,
                self.input,
                &mut self.document.namespaces,
            )?;
        }
        let namespace = self.namespaces.resolve(name.prefix, start)?;
        let first = self.document.attributes.len();
        let many_attributes = self.attributes.len() > LINEAR_LIMIT;
        if many_attributes {
            self.attribute_names.clear();
        }
        for attribute in self.attributes.drain(..) {
            // Unprefixed attributes never take the element's default namespace.
            let namespace = match attribute.name.prefix {
                None => None,
                prefix => self.namespaces.resolve(prefix, attribute.offset)?,
            };
            let local = attribute.name.local;
            let range = source_range(self.input, local, attribute.offset)?;
            let duplicate = if many_attributes {
                !self.attribute_names.insert((namespace, local))
            } else {
                self.document.attributes[first..].iter().any(|attribute| {
                    attribute.namespace == namespace
                        && &self.input[attribute.local.clone()] == local
                })
            };
            if duplicate {
                return Err(Error::invalid(attribute.offset, "duplicate XML attribute"));
            }
            let value = normalize(attribute.value, ValueKind::Attribute)?;
            self.document.attributes.push(AttributeData {
                namespace,
                local: range,
                value: Value::from_normalized(self.input, value, attribute.offset)?,
            });
        }

        let depth = self.open.len() + 1;
        if depth > self.limits.depth {
            return Err(Error::DepthLimit);
        }
        if self.document.elements >= self.limits.elements {
            return Err(Error::ElementLimit);
        }
        let first = u32::try_from(first).map_err(|_| Error::NodeLimit)?;
        let end = u32::try_from(self.document.attributes.len()).map_err(|_| Error::NodeLimit)?;
        let node = self.append(Kind::Element {
            local: source_range(self.input, name.local, start)?,
            namespace,
            attributes: first..end,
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

    fn finish(mut self) -> Result<DocumentData, Error> {
        let end = self.input.len();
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

#[derive(Clone, Copy)]
struct Binding {
    namespace: Option<NonZeroU16>,
    scope: usize,
}

struct Namespaces<'input> {
    bindings: CompactMap<&'input str, Binding>,
    uri_indices: CompactMap<Cow<'input, str>, NonZeroU16>,
    known_bindings: CompactMap<(&'input str, Option<NonZeroU16>), ()>,
    changes: Vec<(&'input str, Option<Binding>)>,
}

impl<'input> Namespaces<'input> {
    fn new() -> Self {
        Self {
            bindings: CompactMap::Flat(Vec::new()),
            uri_indices: CompactMap::Flat(Vec::new()),
            known_bindings: CompactMap::Flat(Vec::new()),
            changes: Vec::new(),
        }
    }

    fn bind(
        &mut self,
        prefix: &'input str,
        attribute: Attribute<'input>,
        scope: usize,
        input: &'input str,
        uris: &mut Vec<Value>,
    ) -> Result<(), Error> {
        let offset = attribute.offset;
        if self
            .bindings
            .get(prefix)
            .is_some_and(|binding| binding.scope == scope)
        {
            return Err(Error::invalid(offset, "duplicate XML namespace"));
        }
        let uri = normalize(attribute.value, ValueKind::Attribute)?;
        if prefix == "xmlns" || uri == XMLNS_NS || ((prefix == "xml") != (uri == XML_NS)) {
            return Err(Error::invalid(
                offset,
                "invalid binding of a reserved XML namespace",
            ));
        }
        let namespace = if uri.is_empty() {
            if !prefix.is_empty() {
                return Err(Error::invalid(offset, "empty XML namespace for a prefix"));
            }
            None
        } else if uri == XML_NS {
            Some(XML_NAMESPACE_ID)
        } else if let Some(&known) = self.uri_indices.get(uri.as_ref()) {
            Some(known)
        } else {
            // Aliases share the same URI ID, including escaped declarations.
            let index = u16::try_from(uris.len())
                .ok()
                .and_then(|index| index.checked_add(2))
                .and_then(NonZeroU16::new)
                .ok_or_else(|| {
                    Error::invalid(offset, "too many distinct XML namespace bindings")
                })?;
            uris.push(Value::from_normalized(input, uri.clone(), offset)?);
            self.uri_indices.insert(uri, index);
            Some(index)
        };
        if prefix != "xml" {
            self.known_bindings.insert((prefix, namespace), ());
        }
        // The implicit "xml" binding counts toward the limit too.
        if self.known_bindings.len() >= MAX_NAMESPACES {
            return Err(Error::invalid(
                offset,
                "too many distinct XML namespace bindings",
            ));
        }
        let prior = self.bindings.insert(prefix, Binding { namespace, scope });
        self.changes.push((prefix, prior));
        Ok(())
    }

    fn restore(&mut self, mark: usize) {
        for (prefix, prior) in self.changes.drain(mark..).rev() {
            if let Some(binding) = prior {
                self.bindings.insert(prefix, binding);
            } else {
                self.bindings.remove(&prefix);
            }
        }
    }

    fn resolve(&self, prefix: Option<&str>, offset: usize) -> Result<Option<NonZeroU16>, Error> {
        if prefix == Some("xml") {
            return Ok(Some(XML_NAMESPACE_ID));
        }
        let index = self
            .bindings
            .get(prefix.unwrap_or(""))
            .and_then(|binding| binding.namespace);
        if prefix.is_some() && index.is_none() {
            return Err(Error::invalid(offset, "undeclared XML namespace prefix"));
        }
        Ok(index)
    }
}

/// Most SVGs declare only their default namespace. Promote unusually large
/// sets to a hash table to keep lookup costs bounded as the document grows.
enum CompactMap<K, V> {
    Flat(Vec<(K, V)>),
    Hashed(HashMap<K, V, RandomState>),
}

impl<K: Eq + Hash, V> CompactMap<K, V> {
    fn get<Q: ?Sized + Eq + Hash>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        match self {
            Self::Flat(entries) => entries
                .iter()
                .find_map(|(name, value)| (name.borrow() == key).then_some(value)),
            Self::Hashed(entries) => entries.get(key),
        }
    }

    fn insert(&mut self, key: K, value: V) -> Option<V> {
        match self {
            Self::Hashed(entries) => entries.insert(key, value),
            Self::Flat(entries) => {
                if let Some((_, prior)) = entries.iter_mut().find(|(name, _)| *name == key) {
                    return Some(std::mem::replace(prior, value));
                }
                if entries.len() < LINEAR_LIMIT {
                    entries.push((key, value));
                } else {
                    let mut hashed: HashMap<_, _, RandomState> =
                        std::mem::take(entries).into_iter().collect();
                    hashed.insert(key, value);
                    *self = Self::Hashed(hashed);
                }
                None
            }
        }
    }

    fn remove(&mut self, key: &K) {
        match self {
            Self::Flat(entries) => {
                if let Some(index) = entries.iter().position(|(name, _)| name == key) {
                    entries.swap_remove(index);
                }
            }
            Self::Hashed(entries) => {
                entries.remove(key);
            }
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Flat(entries) => entries.len(),
            Self::Hashed(entries) => entries.len(),
        }
    }
}
