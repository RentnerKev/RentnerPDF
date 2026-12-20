//! Where the elements of a document are: line, column and path.
//!
//! Lines start after a line feed, or after a carriage return without one.
//! Columns count UTF-16 code units, as JavaScript strings index text.

use std::collections::HashMap;
use std::fmt::Write as _;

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
    /// Per node ID: line and column of the start tag.
    positions: Vec<(u32, u32)>,
    /// Per node ID: one-based position among the siblings with the same
    /// namespace and local name.
    indices: Vec<u32>,
}

impl Locations {
    pub(crate) fn new(document: &Document<'_>) -> Self {
        let count = document.node_count();
        let mut positions = vec![(0, 0); count];
        let mut indices = vec![0; count];
        let source = document.source();
        let mut scanner = Scanner::default();
        let mut counts = Counts::default();
        for node in document.descendants() {
            let id = node.id().get_usize();
            if let Some(start) = node.start() {
                scanner.advance(source, start);
                if let Some(position) = positions.get_mut(id) {
                    *position = scanner.position();
                }
            }
            if node.is_element() || node.parent().is_none() {
                counts.clear();
                for child in node.children().filter(Node::is_element) {
                    let name = child.tag_name();
                    let index = counts.next((name.namespace(), name.name()));
                    if let Some(slot) = indices.get_mut(child.id().get_usize()) {
                        *slot = index;
                    }
                }
            }
        }
        Self { positions, indices }
    }

    /// One-based line and column of the `<` of an element's start tag.
    pub(crate) fn line_column(&self, node: Node<'_, '_>) -> (u32, u32) {
        self.positions
            .get(node.id().get_usize())
            .copied()
            .unwrap_or((0, 0))
    }

    /// The path of an element with its qualified names as written and its
    /// position among siblings, such as `/rsm:Root[1]/ram:ID[2]`.
    pub(crate) fn path(&self, node: Node<'_, '_>) -> String {
        let steps: Vec<_> = node.ancestors().filter(Node::is_element).collect();
        let mut path = String::new();
        for step in steps.iter().rev() {
            let index = self.indices.get(step.id().get_usize()).copied();
            let _ = write!(path, "/{}[{}]", step.qualified_name(), index.unwrap_or(0));
        }
        path
    }
}

/// Counts siblings by namespace and local name. Small sets stay a list.
#[derive(Default)]
struct Counts<'a> {
    flat: Vec<((Option<&'a str>, &'a str), u32)>,
    hashed: Option<HashMap<(Option<&'a str>, &'a str), u32>>,
}

impl<'a> Counts<'a> {
    fn clear(&mut self) {
        self.flat.clear();
        // A fresh table: clearing a large one per parent would cost its capacity.
        self.hashed = None;
    }

    fn next(&mut self, key: (Option<&'a str>, &'a str)) -> u32 {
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
