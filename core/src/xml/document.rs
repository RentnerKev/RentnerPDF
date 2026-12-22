use std::borrow::Cow;
use std::cell::OnceCell;
use std::fmt;
use std::num::{NonZeroU16, NonZeroU32};
use std::ops::Range;

use super::names::{Candidates, Names};
use super::{Error, range_of};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct NodeId(NonZeroU32);

impl NodeId {
    pub(super) const ROOT: Self = Self(NonZeroU32::MIN);

    pub(crate) fn get_usize(self) -> usize {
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
            Cow::Borrowed(value) => range_of(source, value, offset).map(Self::Source),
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
        /// Offset of the `<` of the start tag.
        start: usize,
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

pub(crate) struct Document<'input> {
    source: Cow<'input, str>,
    data: DocumentData,
    /// The elements by their names, once a lookup asked for them.
    names: OnceCell<Names>,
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
        Self {
            source,
            data,
            names: OnceCell::new(),
        }
    }

    pub(crate) fn source_len(&self) -> usize {
        self.source.len()
    }

    pub(crate) fn source(&self) -> &str {
        &self.source
    }

    /// The number of nodes, the document node included; node IDs index them.
    pub(crate) fn node_count(&self) -> usize {
        self.data.nodes.len()
    }

    pub(crate) fn root(&self) -> Node<'_, 'input> {
        Node {
            doc: self,
            id: NodeId::ROOT,
        }
    }

    pub(crate) fn root_element(&self) -> Option<Node<'_, 'input>> {
        self.root().children().find(Node::is_element)
    }

    pub(crate) fn get_node(&self, id: NodeId) -> Option<Node<'_, 'input>> {
        (id.get_usize() < self.data.nodes.len()).then_some(Node { doc: self, id })
    }

    pub(crate) fn descendants(&self) -> impl ExactSizeIterator<Item = Node<'_, 'input>> {
        self.root().descendants()
    }

    pub(crate) fn element_count(&self) -> usize {
        self.data.elements
    }

    pub(crate) fn max_depth(&self) -> usize {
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
pub(crate) struct Node<'a, 'input> {
    doc: &'a Document<'input>,
    id: NodeId,
}

impl<'a, 'input> Node<'a, 'input> {
    pub(crate) fn id(self) -> NodeId {
        self.id
    }

    pub(crate) fn is_element(&self) -> bool {
        matches!(self.data().kind, Kind::Element { .. })
    }

    pub(crate) fn is_text(&self) -> bool {
        matches!(self.data().kind, Kind::Text(_))
    }

    pub(crate) fn tag_name(self) -> ExpandedName<'a, 'a> {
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

    /// The local name of an element, empty for other nodes.
    pub(crate) fn local_name(self) -> &'a str {
        self.expanded_id().1
    }

    /// The namespace of an element and its local name. Namespaces are IDs,
    /// one per URI, so aliases share one and comparing it is cheap.
    pub(super) fn expanded_id(self) -> (Option<NonZeroU16>, &'a str) {
        match &self.data().kind {
            Kind::Element {
                local, namespace, ..
            } => (*namespace, &self.doc.source[local.clone()]),
            _ => (None, ""),
        }
    }

    /// Offset of the `<` of an element's start tag in the source.
    pub(crate) fn start(self) -> Option<usize> {
        match &self.data().kind {
            Kind::Element { start, .. } => Some(*start),
            _ => None,
        }
    }

    /// The qualified name of an element as written, such as `ram:ID`.
    pub(crate) fn qualified_name(self) -> &'a str {
        match &self.data().kind {
            Kind::Element { start, local, .. } => self
                .doc
                .source
                .get(start + 1..local.end)
                .unwrap_or_default(),
            _ => "",
        }
    }

    /// The character data directly in an element, CDATA sections included,
    /// without the text of its children.
    pub(crate) fn own_text(self) -> Cow<'a, str> {
        let mut texts = self.children().filter_map(|node| match &node.data().kind {
            Kind::Text(text) => Some(text.text(&self.doc.source)),
            _ => None,
        });
        let Some(first) = texts.next() else {
            return Cow::Borrowed("");
        };
        match texts.next() {
            None => Cow::Borrowed(first),
            Some(second) => {
                let mut text = String::from(first);
                text.push_str(second);
                texts.for_each(|more| text.push_str(more));
                Cow::Owned(text)
            }
        }
    }

    pub(crate) fn attribute<'ns, 'local>(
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

    pub(crate) fn attributes(self) -> impl Iterator<Item = Attribute<'a, 'input>> {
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

    pub(crate) fn text(self) -> Option<&'a str> {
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

    pub(crate) fn pi(self) -> Option<ProcessingInstruction<'a>> {
        match &self.data().kind {
            Kind::Pi(target) => Some(ProcessingInstruction {
                target: &self.doc.source[target.clone()],
            }),
            _ => None,
        }
    }

    pub(crate) fn parent(self) -> Option<Self> {
        self.data().parent.map(|id| Self { doc: self.doc, id })
    }

    pub(crate) fn ancestors(self) -> impl Iterator<Item = Self> {
        std::iter::successors(Some(self), |node| node.parent())
    }

    pub(crate) fn children(self) -> impl DoubleEndedIterator<Item = Self> {
        let last = self.data().last_child;
        Children {
            doc: self.doc,
            front: last.and_then(|_| NodeId::from_index(self.id.get_usize() + 1)),
            back: last,
        }
    }

    pub(crate) fn descendants(self) -> impl ExactSizeIterator<Item = Self> {
        let count = self.data().subtree_end - self.id.0.get() + 1;
        (0..count).map(move |offset| Self {
            doc: self.doc,
            id: NodeId(self.id.0.saturating_add(offset)),
        })
    }

    /// The elements of the subtree, the node itself included, that may have
    /// one of the local names, in document order. It also gives elements of
    /// a few other names, so the caller compares them.
    pub(crate) fn candidates(
        self,
        locals: &mut dyn Iterator<Item = &str>,
    ) -> Candidates<'a, 'input> {
        Candidates::new(self, self.names(), locals)
    }

    /// False if no element of the document has the local name, without
    /// looking at one; true also for a few names that none has.
    pub(crate) fn document_may_have(self, local: &str) -> bool {
        self.names().may_have(local)
    }

    fn names(self) -> &'a Names {
        self.doc.names.get_or_init(|| Names::new(self.doc))
    }

    /// The node of the same document at `index`, as node IDs count them.
    pub(super) fn of_document(self, index: usize) -> Option<Self> {
        self.doc.get_node(NodeId::from_index(index)?)
    }

    /// The node `id` if it is in the subtree of this one.
    pub(super) fn descendant(self, id: NodeId) -> Option<Self> {
        (self.id <= id && id.0.get() <= self.data().subtree_end)
            .then_some(Self { doc: self.doc, id })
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

pub(crate) struct ExpandedName<'ns, 'local> {
    namespace: Option<&'ns str>,
    local: &'local str,
}

impl<'ns, 'local> ExpandedName<'ns, 'local> {
    pub(crate) fn name(&self) -> &'local str {
        self.local
    }

    pub(crate) fn namespace(&self) -> Option<&'ns str> {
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

pub(crate) struct Attribute<'a, 'input> {
    doc: &'a Document<'input>,
    data: &'a AttributeData,
}

impl<'a, 'input> Attribute<'a, 'input> {
    pub(crate) fn name(&self) -> &'a str {
        &self.doc.source[self.data.local.clone()]
    }

    pub(crate) fn namespace(&self) -> Option<&'a str> {
        self.doc.namespace(self.data.namespace)
    }

    pub(crate) fn value(&self) -> &'a str {
        self.data.value.text(&self.doc.source)
    }
}

pub(crate) struct ProcessingInstruction<'input> {
    pub(crate) target: &'input str,
}
