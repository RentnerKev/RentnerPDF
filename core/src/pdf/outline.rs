//! The document outline, also known as bookmarks.

use crate::pdf::destination::XyzDestination;
use crate::pdf::serialize::{Section, Serializer};
use crate::pdf::writer::writers::{Outline as PdfOutline, OutlineItem};
use crate::pdf::writer::{Chunk, Finish, Name, Ref, TextStr};

/// The outline of a document: a tree of entries that lead to places in it.
#[derive(Debug, Clone, Default)]
pub struct Outline {
    children: Vec<OutlineNode>,
}

impl Outline {
    /// An empty outline.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a top-level entry.
    pub fn push_child(&mut self, node: OutlineNode) {
        self.children.push(node);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.children.is_empty()
    }

    pub(crate) fn serialize(&self, ser: &mut Serializer, root: Ref) {
        let mut chunk = ser.new_chunk();
        let children = serialize_children(&self.children, root, &mut chunk, ser);
        let mut outline = chunk.outline(root);
        if let Some(children) = &children {
            children.write_outline(&mut outline);
        }
        outline.finish();
        ser.chunk(Section::Outline).extend(&chunk);
    }
}

/// An entry of the outline.
#[derive(Debug, Clone)]
pub struct OutlineNode {
    children: Vec<OutlineNode>,
    text: String,
    destination: XyzDestination,
    open: bool,
}

impl OutlineNode {
    /// A closed entry with a title and the place it leads to.
    pub fn new(text: String, destination: XyzDestination) -> Self {
        Self {
            children: Vec::new(),
            text,
            destination,
            open: false,
        }
    }

    /// Sets whether the children of the entry are shown when the document opens.
    pub fn with_open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Appends a child entry.
    pub fn push_child(&mut self, node: OutlineNode) {
        self.children.push(node);
    }

    /// Writes the entry; returns the number of entries that are visible below the parent.
    fn serialize(
        &self,
        ser: &mut Serializer,
        parent: Ref,
        root: Ref,
        links: (Option<Ref>, Option<Ref>),
        chunk: &mut Chunk,
    ) -> usize {
        let (next, prev) = links;
        let children = serialize_children(&self.children, root, chunk, ser);
        let mut entry = chunk.outline_item(root);
        entry.parent(parent);
        if let Some(next) = next {
            entry.next(next);
        }
        if let Some(prev) = prev {
            entry.prev(prev);
        }
        if let Some(children) = &children {
            children.write_item(&mut entry, !self.open);
        }
        entry.title(TextStr(&self.text));
        let destination = ser.register_xyz_destination(self.destination.clone());
        entry.pair(Name(b"Dest"), destination);
        entry.finish();

        // A closed entry counts as one; its children are not visible.
        if self.open {
            1 + children.map_or(0, |children| children.visible_count)
        } else {
            1
        }
    }
}

struct SerializedChildren {
    first: Ref,
    last: Ref,
    visible_count: usize,
}

impl SerializedChildren {
    fn count(&self, negate: bool) -> i32 {
        let count = i32::try_from(self.visible_count).unwrap_or(i32::MAX);
        if negate { -count } else { count }
    }

    fn write_outline(&self, outline: &mut PdfOutline<'_>) {
        outline
            .first(self.first)
            .last(self.last)
            .count(self.count(false));
    }

    fn write_item(&self, item: &mut OutlineItem<'_>, negate: bool) {
        item.first(self.first)
            .last(self.last)
            .count(self.count(negate));
    }
}

fn serialize_children(
    children: &[OutlineNode],
    parent: Ref,
    chunk: &mut Chunk,
    ser: &mut Serializer,
) -> Option<SerializedChildren> {
    if children.is_empty() {
        return None;
    }
    let first = ser.new_ref();
    let mut last = first;
    let mut visible_count = 0;
    let mut prev = None;
    let mut current = first;
    for (index, child) in children.iter().enumerate() {
        let next = (index + 1 < children.len()).then(|| ser.new_ref());
        last = current;
        visible_count += child.serialize(ser, parent, current, (next, prev), chunk);
        prev = Some(current);
        if let Some(next) = next {
            current = next;
        }
    }
    Some(SerializedChildren {
        first,
        last,
        visible_count,
    })
}
