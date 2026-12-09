use std::borrow::Cow;
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};
use std::ops::Range;

use super::{Error, source_range};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(in crate::svg) struct NodeId(NonZeroU32);

impl NodeId {
    pub(super) const ROOT: Self = Self(NonZeroU32::MIN);

    pub(in crate::svg) fn get_usize(self) -> usize {
        self.0.get() as usize - 1
    }

    fn from_index(index: usize) -> Option<Self> {
        let one_based = u32::try_from(index).ok()?.checked_add(1)?;
        NonZeroU32::new(one_based).map(Self)
    }
}

pub(super) enum Value {
    Source(Range<usize>),
    Normalized(String),
}

impl Value {
    pub(super) fn from_normalized(
        source: &str,
        value: Cow<'_, str>,
        offset: usize,
    ) -> Result<Self, Error> {
        match value {
            Cow::Borrowed(value) => source_range(source, value, offset).map(Self::Source),
            Cow::Owned(value) => Ok(Self::Normalized(value)),
        }
    }

    fn append(&mut self, source: &str, fragment: &str) {
        if fragment.is_empty() {
            return;
        }
        match self {
            Self::Source(range) => {
                let mut value = source[range.clone()].to_owned();
                value.push_str(fragment);
                *self = Self::Normalized(value);
            }
            Self::Normalized(value) => value.push_str(fragment),
        }
    }

    fn text<'a>(&'a self, source: &'a str) -> &'a str {
        match self {
            Self::Source(range) => &source[range.clone()],
            Self::Normalized(value) => value,
        }
    }
}

pub(super) enum Kind {
    Root,
    Element {
        local: Range<usize>,
        namespace: Option<NonZeroU16>,
        attributes: Range<u32>,
    },
    Text(Value),
    Comment,
    Pi(Range<usize>),
}

pub(super) struct AttributeData {
    pub(super) namespace: Option<NonZeroU16>,
    pub(super) local: Range<usize>,
    pub(super) value: Value,
}

struct NodeData {
    kind: Kind,
    parent: Option<NodeId>,
    prev_sibling: Option<NodeId>,
    last_child: Option<NodeId>,
    /// Index after the subtree. It is also the next sibling's
    /// index when the node has a next sibling.
    subtree_end: u32,
}

pub(in crate::svg) struct Document<'input> {
    source: Cow<'input, str>,
    data: DocumentData,
}

pub(super) struct DocumentData {
    nodes: Vec<NodeData>,
    pub(super) attributes: Vec<AttributeData>,
    pub(super) namespaces: Vec<Value>,
    pub(super) elements: usize,
    pub(super) max_depth: usize,
}

impl DocumentData {
    pub(super) fn new() -> Self {
        Self {
            nodes: vec![NodeData {
                kind: Kind::Root,
                parent: None,
                prev_sibling: None,
                last_child: None,
                subtree_end: 1,
            }],
            attributes: Vec::new(),
            namespaces: Vec::new(),
            elements: 0,
            max_depth: 0,
        }
    }

    pub(super) fn append(
        &mut self,
        source: &str,
        parent: NodeId,
        kind: Kind,
        node_limit: usize,
    ) -> Option<NodeId> {
        let last_child = self.nodes[parent.get_usize()].last_child;
        if let Kind::Text(fragment) = &kind
            && let Some(previous) = last_child
            && let Kind::Text(text) = &mut self.nodes[previous.get_usize()].kind
        {
            text.append(source, fragment.text(source));
            return Some(previous);
        }
        let index = self.nodes.len();
        if index >= node_limit {
            return None;
        }
        let id = NodeId::from_index(index)?;
        self.nodes.push(NodeData {
            kind,
            parent: Some(parent),
            prev_sibling: last_child,
            last_child: None,
            subtree_end: id.0.get(),
        });
        self.nodes[parent.get_usize()].last_child = Some(id);
        Some(id)
    }

    pub(super) fn close_element(&mut self, id: NodeId) {
        if let Some(last_child) = self.nodes[id.get_usize()].last_child {
            self.nodes[id.get_usize()].subtree_end = self.nodes[last_child.get_usize()].subtree_end;
        }
    }
}

impl<'input> Document<'input> {
    pub(super) fn new(source: Cow<'input, str>, data: DocumentData) -> Self {
        Self { source, data }
    }

    pub(in crate::svg) fn source_len(&self) -> usize {
        self.source.len()
    }

    pub(in crate::svg) fn root(&self) -> Node<'_, 'input> {
        Node {
            doc: self,
            id: NodeId::ROOT,
        }
    }

    pub(in crate::svg) fn root_element(&self) -> Option<Node<'_, 'input>> {
        self.root().children().find(Node::is_element)
    }

    pub(in crate::svg) fn get_node(&self, id: NodeId) -> Option<Node<'_, 'input>> {
        (id.get_usize() < self.data.nodes.len()).then_some(Node { doc: self, id })
    }

    pub(in crate::svg) fn descendants(&self) -> impl ExactSizeIterator<Item = Node<'_, 'input>> {
        self.root().descendants()
    }

    pub(in crate::svg) fn element_count(&self) -> usize {
        self.data.elements
    }

    pub(in crate::svg) fn max_depth(&self) -> usize {
        self.data.max_depth
    }

    fn namespace(&self, id: Option<NonZeroU16>) -> Option<&str> {
        id.map(|id| {
            if id == super::XML_NAMESPACE_ID {
                super::XML_NS
            } else {
                self.data.namespaces[usize::from(id.get()) - 2].text(&self.source)
            }
        })
    }
}

impl fmt::Debug for Document<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Document")
            .field("nodes", &self.data.nodes.len())
            .field("elements", &self.data.elements)
            .field("max_depth", &self.data.max_depth)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy)]
pub(in crate::svg) struct Node<'a, 'input> {
    doc: &'a Document<'input>,
    id: NodeId,
}

impl<'a, 'input> Node<'a, 'input> {
    pub(in crate::svg) fn id(self) -> NodeId {
        self.id
    }

    pub(in crate::svg) fn is_element(&self) -> bool {
        matches!(self.data().kind, Kind::Element { .. })
    }

    pub(in crate::svg) fn is_text(&self) -> bool {
        matches!(self.data().kind, Kind::Text(_))
    }

    pub(in crate::svg) fn tag_name(self) -> ExpandedName<'a, 'a> {
        match &self.data().kind {
            Kind::Element {
                local, namespace, ..
            } => ExpandedName {
                namespace: self.doc.namespace(*namespace),
                local: &self.doc.source[local.clone()],
            },
            _ => ExpandedName {
                namespace: None,
                local: "",
            },
        }
    }

    pub(in crate::svg) fn attribute<'ns, 'local>(
        self,
        name: impl Into<ExpandedName<'ns, 'local>>,
    ) -> Option<&'a str> {
        let name = name.into();
        let mut matching = self
            .attributes()
            .filter(|attribute| attribute.name() == name.local);
        if let Some(uri) = name.namespace {
            // A qualified lookup also compares the namespace URI.
            return matching
                .find(|attribute| attribute.namespace() == Some(uri))
                .map(|attribute| attribute.value());
        }
        // A bare lookup prefers the attribute without a namespace, as SVG
        // attributes are; without one, the first prefixed attribute with
        // that local name applies.
        let mut prefixed = None;
        for attribute in matching {
            if attribute.namespace().is_none() {
                return Some(attribute.value());
            }
            if prefixed.is_none() {
                prefixed = Some(attribute);
            }
        }
        prefixed.map(|attribute| attribute.value())
    }

    pub(in crate::svg) fn attributes(self) -> impl Iterator<Item = Attribute<'a, 'input>> {
        let attributes = match &self.data().kind {
            Kind::Element { attributes, .. } => {
                &self.doc.data.attributes[attributes.start as usize..attributes.end as usize]
            }
            _ => &[],
        };
        attributes.iter().map(move |data| Attribute {
            doc: self.doc,
            data,
        })
    }

    pub(in crate::svg) fn text(self) -> Option<&'a str> {
        let node = if self.is_element() {
            self.children().next()?
        } else {
            self
        };
        match &node.data().kind {
            Kind::Text(text) => Some(text.text(&self.doc.source)),
            _ => None,
        }
    }

    pub(in crate::svg) fn pi(self) -> Option<ProcessingInstruction<'a>> {
        match &self.data().kind {
            Kind::Pi(target) => Some(ProcessingInstruction {
                target: &self.doc.source[target.clone()],
            }),
            _ => None,
        }
    }

    pub(in crate::svg) fn parent(self) -> Option<Self> {
        self.data().parent.map(|id| Self { doc: self.doc, id })
    }

    pub(in crate::svg) fn ancestors(self) -> impl Iterator<Item = Self> {
        std::iter::successors(Some(self), |node| node.parent())
    }

    pub(in crate::svg) fn children(self) -> impl DoubleEndedIterator<Item = Self> {
        let last = self.data().last_child;
        Children {
            doc: self.doc,
            front: last.and_then(|_| NodeId::from_index(self.id.get_usize() + 1)),
            back: last,
        }
    }

    pub(in crate::svg) fn descendants(self) -> impl ExactSizeIterator<Item = Self> {
        let count = self.data().subtree_end - self.id.0.get() + 1;
        (0..count).map(move |offset| Self {
            doc: self.doc,
            id: NodeId(self.id.0.saturating_add(offset)),
        })
    }

    fn data(self) -> &'a NodeData {
        &self.doc.data.nodes[self.id.get_usize()]
    }
}

impl PartialEq for Node<'_, '_> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && std::ptr::eq(self.doc, other.doc)
    }
}

impl Eq for Node<'_, '_> {}

impl fmt::Debug for Node<'_, '_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("Node").field(&self.id).finish()
    }
}

struct Children<'a, 'input> {
    doc: &'a Document<'input>,
    front: Option<NodeId>,
    back: Option<NodeId>,
}

impl<'a, 'input> Iterator for Children<'a, 'input> {
    type Item = Node<'a, 'input>;

    fn next(&mut self) -> Option<Self::Item> {
        let id = self.front?;
        let node = Node { doc: self.doc, id };
        if self.front == self.back {
            self.front = None;
            self.back = None;
        } else {
            self.front = NodeId::from_index(node.data().subtree_end as usize);
        }
        Some(node)
    }
}

impl DoubleEndedIterator for Children<'_, '_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let id = self.back?;
        let node = Node { doc: self.doc, id };
        if self.front == self.back {
            self.front = None;
            self.back = None;
        } else {
            self.back = node.data().prev_sibling;
        }
        Some(node)
    }
}

pub(in crate::svg) struct ExpandedName<'ns, 'local> {
    namespace: Option<&'ns str>,
    local: &'local str,
}

impl<'ns, 'local> ExpandedName<'ns, 'local> {
    pub(in crate::svg) fn name(&self) -> &'local str {
        self.local
    }

    pub(in crate::svg) fn namespace(&self) -> Option<&'ns str> {
        self.namespace
    }
}

impl<'name> From<&'name str> for ExpandedName<'name, 'name> {
    fn from(local: &'name str) -> Self {
        Self {
            namespace: None,
            local,
        }
    }
}

impl<'ns, 'local> From<(&'ns str, &'local str)> for ExpandedName<'ns, 'local> {
    fn from((namespace, local): (&'ns str, &'local str)) -> Self {
        Self {
            namespace: Some(namespace),
            local,
        }
    }
}

pub(in crate::svg) struct Attribute<'a, 'input> {
    doc: &'a Document<'input>,
    data: &'a AttributeData,
}

impl<'a, 'input> Attribute<'a, 'input> {
    pub(in crate::svg) fn name(&self) -> &'a str {
        &self.doc.source[self.data.local.clone()]
    }

    pub(in crate::svg) fn namespace(&self) -> Option<&'a str> {
        self.doc.namespace(self.data.namespace)
    }

    pub(in crate::svg) fn value(&self) -> &'a str {
        self.data.value.text(&self.doc.source)
    }
}

pub(in crate::svg) struct ProcessingInstruction<'input> {
    pub(in crate::svg) target: &'input str,
}
