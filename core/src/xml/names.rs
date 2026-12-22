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
    /// Where each list ends in `elements`; it starts where the one before
    /// it ends.
    ends: [usize; BUCKETS],
    elements: Vec<NodeId>,
}

impl Names {
    pub(super) fn new(document: &Document<'_>) -> Self {
        let elements = || document.descendants().filter(Node::is_element);
        let mut ends = [0; BUCKETS];
        for node in elements() {
            ends[bucket(node.local_name())] += 1;
        }
        // The numbers of elements become the starts of the lists, which
        // move to the ends as the lists fill.
        let mut total = 0;
        for end in &mut ends {
            total += std::mem::replace(end, total);
        }
        let mut sorted = vec![document.root().id(); total];
        for node in elements() {
            let end = &mut ends[bucket(node.local_name())];
            sorted[*end] = node.id();
            *end += 1;
        }
        Self {
            ends,
            elements: sorted,
        }
    }

    fn list(&self, bucket: usize) -> &[NodeId] {
        let start = bucket.checked_sub(1).map_or(0, |before| self.ends[before]);
        &self.elements[start..self.ends[bucket]]
    }

    /// False if no element is named `local`; true also for a few names
    /// that no element has.
    pub(super) fn may_have(&self, local: &str) -> bool {
        !self.list(bucket(local)).is_empty()
    }
}

/// The elements of a subtree from the lists of some names, in document
/// order.
pub(crate) struct Candidates<'a, 'input> {
    subtree: Node<'a, 'input>,
    /// The rest of each list.
    lists: Vec<&'a [NodeId]>,
}

impl<'a, 'input> Candidates<'a, 'input> {
    pub(super) fn new(
        subtree: Node<'a, 'input>,
        names: &'a Names,
        locals: &mut dyn Iterator<Item = &str>,
    ) -> Self {
        let first = subtree.id();
        let lists = locals.map(|local| {
            // Skips to the subtree at once: a document can have as many
            // subtrees to search as it has elements in a list.
            let list = names.list(bucket(local));
            &list[list.partition_point(|&id| id < first)..]
        });
        Self {
            subtree,
            lists: lists.collect(),
        }
    }
}

impl<'a, 'input> Iterator for Candidates<'a, 'input> {
    type Item = Node<'a, 'input>;

    fn next(&mut self) -> Option<Self::Item> {
        let firsts = self.lists.iter().filter_map(|list| list.first());
        let id = *firsts.min()?;
        for list in &mut self.lists {
            // Names of one bucket have the same list.
            if let Some((&first, rest)) = list.split_first()
                && first == id
            {
                *list = rest;
            }
        }
        // The first element after the subtree ends the search.
        self.subtree.descendant(id)
    }
}
