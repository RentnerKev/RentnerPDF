//! Where the elements of a document are: line, column and path.
//!
//! Lines start after a line feed, or after a carriage return without one.
//! Columns count UTF-16 code units, as JavaScript strings index text.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::num::NonZeroU16;

use super::{Document, Node};

/// One-based line and column of `offset` in `source`.
pub(crate) fn line_column(source: &str, offset: usize) -> (u32, u32) {
    let mut scanner = Scanner::default();
    scanner.advance(source, offset);
    scanner.position()
}

/// Line and column of a forward scan; cheap for offsets in document order.
#[derive(Default)]
struct Scanner {
    offset: usize,
    line: u32,
    units: u32,
}

impl Scanner {
    fn advance(&mut self, source: &str, to: usize) {
        let bytes = source.as_bytes();
        let end = to.min(bytes.len());
        for index in self.offset..end {
            let byte = bytes[index];
            if byte == b'\n' || (byte == b'\r' && bytes.get(index + 1) != Some(&b'\n')) {
                self.line = self.line.saturating_add(1);
                self.units = 0;
            } else if byte >= 0xF0 {
                // A character beyond the BMP is two UTF-16 code units.
                self.units = self.units.saturating_add(2);
            } else if !(0x80..0xC0).contains(&byte) {
                // ASCII or a lead byte; continuation bytes add nothing.
                self.units = self.units.saturating_add(1);
            }
        }
        self.offset = self.offset.max(end);
    }

    fn position(&self) -> (u32, u32) {
        (self.line.saturating_add(1), self.units.saturating_add(1))
    }
}

/// The line, column and position among siblings of every element, which
/// one pass over the document computes.
pub(crate) struct Locations {
    /// Per node ID: line and column of the start tag; for other nodes, of
    /// the element that starts last before them, or zeros, so that they
    /// ascend.
    positions: Vec<(u32, u32)>,
    /// Per node ID: one-based position among the siblings with the same
    /// namespace and local name.
    indices: Vec<u32>,
    /// Per node ID: the length in bytes of the path.
    path_lengths: Vec<u32>,
}

impl Locations {
    pub(crate) fn new(document: &Document<'_>) -> Self {
        let count = document.node_count();
        let mut positions = vec![(0, 0); count];
        let mut indices = vec![0_u32; count];
        let mut path_lengths = vec![0_u32; count];
        let source = document.source();
        let mut scanner = Scanner::default();
        let mut position = (0, 0);
        let mut counts = Counts::default();
        for node in document.descendants() {
            let id = node.id().get_usize();
            if let Some(start) = node.start() {
                scanner.advance(source, start);
                position = scanner.position();
                let parent = node.parent().map_or(0, |parent| parent.id().get_usize());
                let digits = indices[id].checked_ilog10().unwrap_or(0) as usize + 1;
                // `/`, the name, `[`, the digits and `]`.
                let step = node.qualified_name().len() + digits + 3;
                path_lengths[id] =
                    path_lengths[parent].saturating_add(u32::try_from(step).unwrap_or(u32::MAX));
            }
            positions[id] = position;
            if node.is_element() || node.parent().is_none() {
                counts.clear();
                for child in node.children().filter(Node::is_element) {
                    let index = counts.next(child.expanded_id());
                    indices[child.id().get_usize()] = index;
                }
            }
        }
        Self {
            positions,
            indices,
            path_lengths,
        }
    }

    /// The element of the document of `root` whose start tag is at a
    /// one-based line and column.
    pub(crate) fn element_at<'a, 'input>(
        &self,
        root: Node<'a, 'input>,
        position: (u32, u32),
    ) -> Option<Node<'a, 'input>> {
        let index = self.positions.partition_point(|&known| known < position);
        root.of_document(index)
            .filter(|node| node.is_element() && self.line_column(*node) == position)
    }

    /// One-based line and column of the `<` of an element's start tag.
    pub(crate) fn line_column(&self, node: Node<'_, '_>) -> (u32, u32) {
        self.positions
            .get(node.id().get_usize())
            .filter(|_| node.is_element())
            .copied()
            .unwrap_or((0, 0))
    }

    /// The path of an element with its qualified names as written and its
    /// position among siblings, such as `/rsm:Root[1]/ram:ID[2]`.
    #[cfg(test)]
    pub(crate) fn path(&self, node: Node<'_, '_>) -> String {
        let mut path = String::with_capacity(self.path_len(node));
        self.write_path(node, &mut path);
        path
    }

    /// The length in bytes of the [`Self::path`] of an element.
    pub(crate) fn path_len(&self, node: Node<'_, '_>) -> usize {
        self.path_lengths
            .get(node.id().get_usize())
            .map_or(0, |&length| length as usize)
    }

    /// Appends the [`Self::path`] of an element to `path`.
    pub(crate) fn write_path(&self, node: Node<'_, '_>, path: &mut String) {
        let steps: Vec<_> = node.ancestors().filter(Node::is_element).collect();
        for step in steps.iter().rev() {
            let _ = write!(path, "/{}[{}]", step.qualified_name(), self.index(*step));
        }
    }

    fn index(&self, node: Node<'_, '_>) -> u32 {
        self.indices
            .get(node.id().get_usize())
            .copied()
            .unwrap_or(0)
    }
}

/// A namespace ID, which aliases share, and a local name.
type Key<'a> = (Option<NonZeroU16>, &'a str);

/// Counts siblings by namespace and local name. Small sets stay a list.
#[derive(Default)]
struct Counts<'a> {
    flat: Vec<(Key<'a>, u32)>,
    hashed: Option<HashMap<Key<'a>, u32>>,
}

impl<'a> Counts<'a> {
    fn clear(&mut self) {
        self.flat.clear();
        // A fresh table: clearing a large one per parent would cost its capacity.
        self.hashed = None;
    }

    fn next(&mut self, key: Key<'a>) -> u32 {
        if let Some(hashed) = &mut self.hashed {
            let count = hashed.entry(key).or_insert(0);
            *count = count.saturating_add(1);
            return *count;
        }
        if let Some((_, count)) = self.flat.iter_mut().find(|(name, _)| *name == key) {
            *count = count.saturating_add(1);
            return *count;
        }
        if self.flat.len() < 16 {
            self.flat.push((key, 1));
            return 1;
        }
        let mut hashed: HashMap<_, _> = self.flat.drain(..).collect();
        hashed.insert(key, 1);
        self.hashed = Some(hashed);
        1
    }
}
