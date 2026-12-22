//! Finding elements by their local names without walking the document for
//! every name.

use super::document::{Document, Node, NodeId};

/// The lists that the names of the elements share.
pub(crate) const BUCKETS: usize = 1 << BUCKET_BITS;
const BUCKET_BITS: u32 = 9;

/// The list of the elements named `local`. Names may share one, so its
/// elements still need a comparison. The length and three characters tell
/// the names of an invoice apart well enough.
pub(crate) fn bucket(local: &str) -> usize {
    let bytes = local.as_bytes();
    let at = |index: usize| bytes.get(index).copied().unwrap_or_default();
    let length = bytes.len();
    let last = at(length.saturating_sub(1));
    let key = u32::from_le_bytes([at(0), at(length / 2), last, length as u8]);
    // Multiplicative hashing: the highest bits mix all of the key.
    (key.wrapping_mul(0x9E37_79B1) >> (u32::BITS - BUCKET_BITS)) as usize
}

/// The elements of a document in lists by the [`bucket`] of their names,
/// each in document order.
pub(super) struct Names {
    first: [Option<NodeId>; BUCKETS],
    /// Per node: the element after it in its list.
    next: Vec<Option<NodeId>>,
}

impl Names {
    pub(super) fn new(document: &Document<'_>) -> Self {
        let mut names = Self {
            first: [None; BUCKETS],
            next: vec![None; document.node_count()],
        };
        let mut last = [None::<NodeId>; BUCKETS];
        for node in document.descendants().filter(Node::is_element) {
            let id = node.id();
            let bucket = bucket(node.local_name());
            match last[bucket].replace(id) {
                Some(previous) => names.next[previous.get_usize()] = Some(id),
                None => names.first[bucket] = Some(id),
            }
        }
        names
    }

    /// False if no element is named `local`; true also for a few names
    /// that no element has.
    pub(super) fn may_have(&self, local: &str) -> bool {
        self.first[bucket(local)].is_some()
    }
}

/// The elements of a subtree from the lists of some names, in document
/// order.
pub(crate) struct Candidates<'a, 'input> {
    subtree: Node<'a, 'input>,
    names: &'a Names,
    /// The next element of each list.
    cursors: Vec<Option<NodeId>>,
}

impl<'a, 'input> Candidates<'a, 'input> {
    pub(super) fn new(
        subtree: Node<'a, 'input>,
        names: &'a Names,
        locals: &mut dyn Iterator<Item = &str>,
    ) -> Self {
        Self {
            subtree,
            names,
            cursors: locals.map(|local| names.first[bucket(local)]).collect(),
        }
    }
}

impl<'a, 'input> Iterator for Candidates<'a, 'input> {
    type Item = Node<'a, 'input>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let id = self.cursors.iter().copied().flatten().min()?;
            // Two names of one list have the same cursor.
            for cursor in &mut self.cursors {
                if *cursor == Some(id) {
                    *cursor = self.names.next[id.get_usize()];
                }
            }
            if let Some(node) = self.subtree.descendant(id) {
                return Some(node);
            }
        }
    }
}
