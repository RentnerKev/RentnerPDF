//! Bounded XML tree reader for untrusted documents: SVG assets and the XML
//! of electronic invoices. XML 1.0 with namespaces, without document type
//! declarations and entities beyond the predefined ones. Element nesting
//! uses an explicit stack.

mod decode;
mod document;
mod encodings;
mod error;
mod location;
mod names;
mod namespaces;
mod tokenizer;
mod value;

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::collections::HashMap;
use std::num::NonZeroU16;
use std::ops::Range;

pub(crate) use decode::{DecodeError, decode};
pub(crate) use document::{Document, Node, NodeId};
pub(crate) use error::{Error, ErrorKind, Limit};
pub(crate) use location::{Locations, line_column};
pub(crate) use names::{BUCKETS, bucket};

use document::{AttributeData, DocumentData, Kind, Value};
use error::Syntax;
use namespaces::Namespaces;
use tokenizer::{Name, SpannedToken, Token, Tokenizer, is_xml_space};
use value::{RawValue, ValueKind, normalize};

const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";
const LINEAR_LIMIT: usize = 16;
const XML_NAMESPACE_ID: NonZeroU16 = NonZeroU16::MIN;

/// The range of `text`, a slice of `source`, in `source`.
fn source_range(source: &str, text: &str) -> Option<Range<usize>> {
    if text.is_empty() {
        return Some(0..0);
    }
    let start = text.as_ptr().addr().checked_sub(source.as_ptr().addr())?;
    let range = start..start.checked_add(text.len())?;
    source.get(range.clone())?;
    Some(range)
}

fn range_of(source: &str, text: &str, offset: usize) -> Result<Range<usize>, Error> {
    source_range(source, text).ok_or_else(|| Error::syntax(offset, Syntax::Internal))
}

/// The most nodes, elements, attributes (namespace declarations included)
/// and levels of nesting that a document may have.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub(crate) nodes: usize,
    pub(crate) elements: usize,
    pub(crate) attributes: usize,
    pub(crate) depth: usize,
}

/// The nodes that the document keeps besides its elements and text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Detail {
    /// Comments and processing instructions too; they separate text nodes.
    Full,
    /// Only elements and text: the character data of an element is one node.
    Content,
}

/// The first character in `source` that XML does not allow anywhere.
pub(crate) fn check_characters(source: &str) -> Result<(), Error> {
    match tokenizer::invalid_character(source, 0) {
        Some(offset) => Err(Error::syntax(offset, Syntax::InvalidCharacter)),
        None => Ok(()),
    }
}

pub(crate) fn parse<'input>(
    input: impl Into<Cow<'input, str>>,
    limits: Limits,
    detail: Detail,
) -> Result<Document<'input>, Error> {
    let input = input.into();
    let mut tokenizer = Tokenizer::new(&input);
    let mut builder = Builder::new(&input, limits, detail);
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
    detail: Detail,
    input: &'input str,
    document: DocumentData,
    open: Vec<Frame<'input>>,
    pending: Option<(Name<'input>, usize)>,
    attributes: Vec<Attribute<'input>>,
    declarations: Vec<(&'input str, Attribute<'input>)>,
    /// A set with zeros as values: the tables that count names have these
    /// types too, and one type needs the code of a hash table only once.
    attribute_names: HashMap<(Option<NonZeroU16>, &'input str), u32>,
    attribute_count: usize,
    namespaces: Namespaces<'input>,
}

impl<'input> Builder<'input> {
    fn new(input: &'input str, limits: Limits, detail: Detail) -> Self {
        Self {
            limits,
            detail,
            input,
            document: DocumentData::new(),
            open: Vec::new(),
            pending: None,
            attributes: Vec::new(),
            declarations: Vec::new(),
            attribute_names: HashMap::default(),
            attribute_count: 0,
            namespaces: Namespaces::new(),
        }
    }

    /// Content outside the root element at `offset`: before or after it.
    fn outside_root(&self, offset: usize) -> Error {
        let syntax = if self.document.elements == 0 {
            Syntax::ExpectedRoot
        } else {
            Syntax::ContentAfterRoot
        };
        Error::syntax(offset, syntax)
    }

    fn token(&mut self, SpannedToken { offset, token }: SpannedToken<'input>) -> Result<(), Error> {
        match token {
            Token::Start(name) => {
                if self.open.is_empty() && self.document.elements != 0 {
                    return Err(Error::syntax(offset, Syntax::SecondRoot));
                }
                if name.prefix == Some("xmlns") {
                    return Err(Error::syntax(offset, Syntax::XmlnsElement));
                }
                self.pending = Some((name, offset));
            }
            Token::Attribute { name, value } => {
                // Before the reader keeps the attribute; namespace
                // declarations count too. Syntax errors of the tag come
                // before the limits of depth and elements, as in SVGs.
                self.attribute_count = self.attribute_count.saturating_add(1);
                if self.attribute_count > self.limits.attributes {
                    let start = self.pending.map_or(offset, |(_, start)| start);
                    return Err(Error::limit(start, Limit::Attributes));
                }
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
            Token::Text(text) if self.open.is_empty() => {
                if let Some(index) = text.raw.bytes().position(|byte| !is_xml_space(byte)) {
                    return Err(self.outside_root(offset + index));
                }
            }
            Token::Cdata(_) if self.open.is_empty() => return Err(self.outside_root(offset)),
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
            Token::Pi(_) | Token::Comment if self.detail == Detail::Content => {}
            Token::Pi(target) => {
                self.append(Kind::Pi(range_of(self.input, target, offset)?))?;
            }
            Token::Comment => {
                self.append(Kind::Comment)?;
            }
        }
        Ok(())
    }

    fn append(&mut self, kind: Kind) -> Result<NodeId, Error> {
        let parent = self.open.last().map_or(NodeId::ROOT, |frame| frame.node);
        let offset = self.input.len();
        self.document
            .append(self.input, parent, kind, self.limits.nodes)
            .ok_or_else(|| Error::limit(offset, Limit::Nodes))
    }

    fn open_element(&mut self, empty: bool, offset: usize) -> Result<(), Error> {
        let (name, start) = self
            .pending
            .take()
            .ok_or_else(|| Error::syntax(offset, Syntax::Internal))?;
        let namespace_mark = self.namespaces.mark();
        // Declarations apply to every name in the tag, regardless of order.
        for (prefix, attribute) in self.declarations.drain(..) {
            let qualified = attribute.name.qualified(self.input);
            self.namespaces.bind(
                prefix,
                attribute,
                qualified,
                namespace_mark,
                self.input,
                &mut self.document.namespaces,
            )?;
        }
        let namespace = self.namespaces.resolve(name.prefix, start, self.input)?;
        let first = self.document.attributes.len();
        let many_attributes = self.attributes.len() > LINEAR_LIMIT;
        if many_attributes {
            self.attribute_names.clear();
        }
        for attribute in self.attributes.drain(..) {
            // Unprefixed attributes never take the element's default namespace.
            let namespace = match attribute.name.prefix {
                None => None,
                prefix => self
                    .namespaces
                    .resolve(prefix, attribute.offset, self.input)?,
            };
            let local = attribute.name.local;
            let range = range_of(self.input, local, attribute.offset)?;
            let duplicate = if many_attributes {
                self.attribute_names.insert((namespace, local), 0).is_some()
            } else {
                self.document.attributes[first..].iter().any(|attribute| {
                    attribute.namespace == namespace
                        && &self.input[attribute.local.clone()] == local
                })
            };
            if duplicate {
                return Err(Error::syntax(
                    attribute.offset,
                    Syntax::RepeatedAttribute(attribute.name.qualified(self.input)),
                ));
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
            return Err(Error::limit(start, Limit::Depth));
        }
        if self.document.elements >= self.limits.elements {
            return Err(Error::limit(start, Limit::Elements));
        }
        let first = u32::try_from(first).map_err(|_| Error::limit(start, Limit::Attributes))?;
        let end = u32::try_from(self.document.attributes.len())
            .map_err(|_| Error::limit(start, Limit::Attributes))?;
        let node = self.append(Kind::Element {
            start,
            local: range_of(self.input, name.local, start)?,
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
        let Some(frame) = self.open.pop() else {
            return Err(self.outside_root(offset));
        };
        if frame.name != name {
            return Err(Error::syntax(
                offset,
                Syntax::MismatchedEndTag {
                    open: frame.name.qualified(self.input),
                    end: name.qualified(self.input),
                },
            ));
        }
        self.document.close_element(frame.node);
        self.namespaces.restore(frame.namespace_mark);
        Ok(())
    }

    fn finish(mut self) -> Result<DocumentData, Error> {
        let end = self.input.len();
        if let Some((name, _)) = self.pending {
            let name = name.qualified(self.input);
            return Err(Error::syntax(end, Syntax::UnclosedStartTag(name)));
        }
        if let Some(frame) = self.open.last() {
            let name = frame.name.qualified(self.input);
            return Err(Error::syntax(end, Syntax::Unclosed(name)));
        }
        if self.document.elements == 0 {
            return Err(Error::syntax(end, Syntax::NoRoot));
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
