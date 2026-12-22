//! Namespace bindings in scope while the reader builds the tree.

use std::borrow::{Borrow, Cow};
use std::collections::HashMap;
use std::hash::Hash;
use std::num::NonZeroU16;
use std::ops::Range;

use super::document::Value;
use super::error::{Error, Syntax};
use super::value::{ValueKind, normalize};
use super::{Attribute, LINEAR_LIMIT, XML_NAMESPACE_ID, XML_NS, XMLNS_NS};

const MAX_NAMESPACES: usize = u16::MAX as usize + 1;

#[derive(Clone, Copy)]
struct Binding {
    namespace: Option<NonZeroU16>,
    scope: usize,
}

pub(super) struct Namespaces<'input> {
    bindings: CompactMap<&'input str, Binding>,
    uri_indices: CompactMap<Cow<'input, str>, NonZeroU16>,
    /// The keys have the type of `Builder::attribute_names`, so that both
    /// share the code of the hash table.
    known_bindings: CompactMap<(Option<NonZeroU16>, &'input str), ()>,
    changes: Vec<(&'input str, Option<Binding>)>,
}

impl<'input> Namespaces<'input> {
    pub(super) fn new() -> Self {
        Self {
            bindings: CompactMap::Flat(Vec::new()),
            uri_indices: CompactMap::Flat(Vec::new()),
            known_bindings: CompactMap::Flat(Vec::new()),
            changes: Vec::new(),
        }
    }

    /// The scope that [`Self::restore`] returns to.
    pub(super) fn mark(&self) -> usize {
        self.changes.len()
    }

    /// Binds `prefix` ("" for the default namespace) by the declaration
    /// `attribute`, whose qualified name has the range `name`.
    pub(super) fn bind(
        &mut self,
        prefix: &'input str,
        attribute: Attribute<'input>,
        name: Range<usize>,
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
            return Err(Error::syntax(offset, Syntax::RepeatedNamespace(name)));
        }
        let uri = normalize(attribute.value, ValueKind::Attribute)?;
        if prefix == "xmlns" || uri == XMLNS_NS {
            return Err(Error::syntax(offset, Syntax::ReservedXmlns));
        }
        if (prefix == "xml") != (uri == XML_NS) {
            return Err(Error::syntax(offset, Syntax::ReservedXml));
        }
        let namespace = if uri.is_empty() {
            if !prefix.is_empty() {
                let prefix = attribute.name.qualified(input);
                let prefix = prefix.start + "xmlns:".len()..prefix.end;
                return Err(Error::syntax(offset, Syntax::EmptyPrefixNamespace(prefix)));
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
                .ok_or_else(|| Error::syntax(offset, Syntax::TooManyNamespaces))?;
            uris.push(Value::from_normalized(input, uri.clone(), offset)?);
            self.uri_indices.insert(uri, index);
            Some(index)
        };
        if prefix != "xml" {
            self.known_bindings.insert((namespace, prefix), ());
        }
        // The implicit "xml" binding counts toward the limit too.
        if self.known_bindings.len() >= MAX_NAMESPACES {
            return Err(Error::syntax(offset, Syntax::TooManyNamespaces));
        }
        let prior = self.bindings.insert(prefix, Binding { namespace, scope });
        self.changes.push((prefix, prior));
        Ok(())
    }

    pub(super) fn restore(&mut self, mark: usize) {
        for (prefix, prior) in self.changes.drain(mark..).rev() {
            if let Some(binding) = prior {
                self.bindings.insert(prefix, binding);
            } else {
                self.bindings.remove(&prefix);
            }
        }
    }

    /// The namespace of `prefix`, which is at `offset` in `input`.
    pub(super) fn resolve(
        &self,
        prefix: Option<&str>,
        offset: usize,
        input: &str,
    ) -> Result<Option<NonZeroU16>, Error> {
        if prefix == Some("xml") {
            return Ok(Some(XML_NAMESPACE_ID));
        }
        let index = self
            .bindings
            .get(prefix.unwrap_or(""))
            .and_then(|binding| binding.namespace);
        match prefix {
            Some(prefix) if index.is_none() => {
                let range = super::source_range(input, prefix).unwrap_or(0..0);
                Err(Error::syntax(offset, Syntax::UndeclaredPrefix(range)))
            }
            _ => Ok(index),
        }
    }
}

/// Most documents declare only a few namespaces. Promote unusually large
/// sets to a hash table to keep lookup costs bounded as the document grows.
enum CompactMap<K, V> {
    Flat(Vec<(K, V)>),
    Hashed(HashMap<K, V>),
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
                    let mut hashed: HashMap<_, _> = std::mem::take(entries).into_iter().collect();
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
