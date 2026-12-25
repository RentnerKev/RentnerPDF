//! Tagged PDF output: marked content for the display list's [`MarkSpan`]s
//! and the structure tree as the PDF output's tag tree. Its serialize settings
//! (tagging is on by default; PDF/UA-1 adds its validator) come from
//! [`crate::standard`].
//!
//! The PDF output requires every identifier it hands out to have exactly one parent
//! in the tag tree. The structure tree places every content key the painter
//! marks; keys it does not place (none, by construction) are appended to the
//! document element instead of failing the export.

use std::collections::BTreeMap;
use std::mem;
use std::num::{NonZeroU16, NonZeroU32};

use crate::geometry::Rect as PdfRect;

use super::geom::Rect;
use crate::pdf::Surface;
use crate::pdf::tagging::{
    Artifact, ArtifactType, BBox, ContentTag, Identifier, Node, TableHeaderScope, Tag, TagGroup,
    TagId, TagKind, TagTree,
};

use crate::display::{ArtifactKind, ContentKey, ElementKind, Kid, Mark, MarkSpan, Structure};
use crate::ir::HeaderScope;
use crate::tagging::StandardRole;

/// The identifiers the PDF output returned for marked content and tagged
/// annotations, per content key in paint order.
#[derive(Default)]
pub(super) struct Leaves {
    dense: Vec<LeafSlot>,
    sparse: BTreeMap<ContentKey, LeafSlot>,
    populated: usize,
}

#[derive(Default)]
struct LeafSlot {
    content: Vec<Identifier>,
    annotations: Vec<Identifier>,
}

impl Leaves {
    pub(super) fn annotation(&mut self, key: ContentKey, id: Identifier) {
        self.slot(key).annotations.push(id);
    }

    fn content(&mut self, key: ContentKey, id: Identifier) {
        self.slot(key).content.push(id);
    }

    fn slot(&mut self, key: ContentKey) -> &mut LeafSlot {
        let ContentKey::Box(index) = key else {
            return self.sparse.entry(key).or_default();
        };
        let index = index as usize;
        // Only box indices use dense storage. Skipped boxes and outliers must
        // not make the vector grow without proportional painted box content.
        if index >= self.dense.len() && index < self.populated.saturating_mul(4).max(32) {
            self.dense.resize_with(index + 1, LeafSlot::default);
            while let Some(entry) = self.sparse.first_entry()
                && let ContentKey::Box(index) = *entry.key()
                && (index as usize) < self.dense.len()
            {
                let (_, slot) = entry.remove_entry();
                self.dense[index as usize] = slot;
            }
        }
        let slot = match self.dense.get_mut(index) {
            Some(slot) => slot,
            None => self.sparse.entry(key).or_default(),
        };
        if slot.content.is_empty() && slot.annotations.is_empty() {
            self.populated += 1;
        }
        slot
    }

    fn take(&mut self, key: ContentKey, annotations: bool) -> Vec<Identifier> {
        let slot = match key {
            ContentKey::Box(index) => self.dense.get_mut(index as usize),
            ContentKey::Inline { .. } => None,
        }
        .or_else(|| self.sparse.get_mut(&key));
        match slot {
            Some(slot) if annotations => mem::take(&mut slot.annotations),
            Some(slot) => mem::take(&mut slot.content),
            None => Vec::new(),
        }
    }

    fn append_remaining(mut self, nodes: &mut Vec<Node>) {
        // The dense keys always precede the sparse ones. Content comes
        // first, then annotations, each in key order.
        for slot in self.dense.iter_mut().chain(self.sparse.values_mut()) {
            nodes.extend(slot.content.drain(..).map(Node::Leaf));
        }
        for slot in self.dense.into_iter().chain(self.sparse.into_values()) {
            nodes.extend(slot.annotations.into_iter().map(Node::Leaf));
        }
    }
}

/// Opens and closes marked content along a page's items. Marked content
/// never spans the push or pop of a clip or an opacity group, so it nests
/// with the graphics state saves and restores and with the form XObject of a
/// group: the marker ends it before such a boundary and starts the same mark
/// again before the next item that draws.
pub(super) struct Marker<'a> {
    spans: std::iter::Peekable<std::slice::Iter<'a, MarkSpan>>,
    /// The mark of the current span.
    current: Option<Mark>,
    open: bool,
    /// The page box, the bounding box of background artifacts.
    page: Option<PdfRect>,
}

impl<'a> Marker<'a> {
    pub(super) fn new(spans: &'a [MarkSpan], width: f32, height: f32) -> Self {
        Self {
            spans: spans.iter().peekable(),
            current: None,
            open: false,
            page: Rect::from_xywh(0.0, 0.0, width, height).map(Rect::to_pdf),
        }
    }

    /// Starts the marked content of item `index`, if a span starts there or
    /// its span was interrupted by a `boundary`; ends it before one.
    pub(super) fn before(
        &mut self,
        index: usize,
        boundary: bool,
        surface: &mut Surface<'_>,
        leaves: &mut Leaves,
    ) {
        let mut start = None;
        while let Some(span) = self.spans.next_if(|span| span.start <= index) {
            start = Some(span.mark);
        }
        if let Some(mark) = start {
            self.end(surface);
            self.current = Some(mark);
        }
        if boundary {
            self.end(surface);
            return;
        }
        let Some(mark) = self.current.filter(|_| !self.open) else {
            return;
        };
        let tag = match mark {
            Mark::Content(_) => ContentTag::Other,
            Mark::Artifact(kind) => ContentTag::Artifact(self.artifact(kind)),
        };
        let id = surface.start_tagged(tag);
        self.open = true;
        if let Mark::Content(key) = mark {
            leaves.content(key, id);
        }
    }

    /// Ends the open marked content, if any.
    pub(super) fn end(&mut self, surface: &mut Surface<'_>) {
        if self.open {
            surface.end_tagged();
            self.open = false;
        }
    }

    fn artifact(&self, kind: ArtifactKind) -> Artifact {
        match kind {
            ArtifactKind::Layout => Artifact::with_kind(ArtifactType::Layout),
            // Background artifacts need a bounding box in PDF 1.7.
            ArtifactKind::Background => match self.page {
                Some(page) => Artifact::new(ArtifactType::Background, Some(page)),
                None => Artifact::with_kind(ArtifactType::Layout),
            },
            ArtifactKind::Header => Artifact::with_kind(ArtifactType::Header),
            ArtifactKind::Footer => Artifact::with_kind(ArtifactType::Footer),
            ArtifactKind::Pagination => Artifact::with_kind(ArtifactType::PaginationOther),
        }
    }
}

/// The tag tree of `structure` with the identifiers in `leaves`; the
/// document element gets `lang`.
pub(super) fn tag_tree(structure: &Structure, leaves: Leaves, lang: Option<&str>) -> TagTree {
    let mut tree = TagTree::new().with_lang(lang.map(str::to_owned));
    let mut builder = TreeBuilder {
        structure,
        leaves,
        header_ids: HeaderIds::default(),
    };
    for kid in &structure.roots {
        builder.append(*kid, &mut tree.children);
    }
    // Content the structure does not place, so every identifier has its
    // parent (the PDF output fails the export otherwise).
    builder.leaves.append_remaining(&mut tree.children);
    tree
}

struct TreeBuilder<'a> {
    structure: &'a Structure,
    leaves: Leaves,
    header_ids: HeaderIds,
}

impl TreeBuilder<'_> {
    /// Appends a key's identifiers or an element's group. An empty
    /// element disappears, except a table row or cell.
    fn append(&mut self, kid: Kid, nodes: &mut Vec<Node>) {
        let index = match kid {
            Kid::Content(key) | Kid::Annotations(key) => {
                let ids = self.leaves.take(key, matches!(kid, Kid::Annotations(_)));
                nodes.extend(ids.into_iter().map(Node::Leaf));
                return;
            }
            Kid::Element(index) => index,
        };
        let Some(element) = self.structure.elements.get(index) else {
            return;
        };
        let mut children = Vec::new();
        for kid in &element.kids {
            self.append(*kid, &mut children);
        }
        let keep_empty = matches!(
            element.kind,
            ElementKind::TableRow | ElementKind::HeaderCell { .. } | ElementKind::DataCell { .. }
        );
        if children.is_empty() && !keep_empty {
            return;
        }
        let mut tag = tag_kind(
            index,
            &element.kind,
            element.alt.as_deref(),
            &mut self.header_ids,
        );
        // A `lang` that is not a language tag was reported while checking
        // the document; the enclosing language applies instead.
        if let Some(lang) = &element.lang
            && crate::metadata::is_language_tag(lang)
        {
            tag = tag.with_lang(Some(lang.clone()));
        }
        if let Some(alt) = &element.alt
            && !matches!(
                element.kind,
                ElementKind::Figure(_) | ElementKind::Standard(StandardRole::Formula)
            )
        {
            tag = tag.with_alt_text(Some(alt.clone()));
        }
        nodes.push(Node::Group(TagGroup::with_children(tag, children)));
    }
}

fn span(value: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(value).filter(|span| span.get() > 1)
}

/// The PDF output's tag for an element kind.
fn tag_kind(index: usize, kind: &ElementKind, alt: Option<&str>, ids: &mut HeaderIds) -> TagKind {
    match kind {
        ElementKind::Part => Tag::Part.into(),
        ElementKind::Section => Tag::Section.into(),
        ElementKind::Article => Tag::Article.into(),
        ElementKind::Division => Tag::Div.into(),
        ElementKind::BlockQuote => Tag::BlockQuote.into(),
        ElementKind::Caption => Tag::Caption.into(),
        ElementKind::Paragraph => Tag::P.into(),
        ElementKind::Heading { level, title } => {
            let level = NonZeroU16::new(u16::from(*level)).unwrap_or(NonZeroU16::MIN);
            Tag::Hn(level, Some(title.clone())).into()
        }
        ElementKind::Code => Tag::Code.into(),
        ElementKind::Standard(role) => match role {
            StandardRole::Span => Tag::Span.into(),
            StandardRole::Em => Tag::Em.into(),
            StandardRole::Strong => Tag::Strong.into(),
            StandardRole::Note => Tag::Note.into(),
            StandardRole::Reference => Tag::Reference.into(),
            StandardRole::Toc => Tag::TOC.into(),
            StandardRole::TocItem => Tag::TOCI.into(),
            StandardRole::Formula => Tag::Formula(alt.map(str::to_owned)).into(),
        },
        ElementKind::List(numbering) => Tag::L(*numbering).into(),
        ElementKind::ListItem => Tag::LI.into(),
        ElementKind::Label(_) => Tag::Lbl.into(),
        ElementKind::ListBody => Tag::LBody.into(),
        ElementKind::Figure(bounds) => {
            let bbox = bounds.and_then(|bounds| {
                let [left, top, right, bottom] = bounds.edges;
                Rect::from_ltrb(left, top, right, bottom)
                    .map(|rect| BBox::new(bounds.page, rect.to_pdf()))
            });
            Tag::Figure(alt.map(str::to_owned)).with_bbox(bbox).into()
        }
        ElementKind::Table => Tag::Table.into(),
        ElementKind::TableHead => Tag::THead.into(),
        ElementKind::TableBody => Tag::TBody.into(),
        ElementKind::TableFoot => Tag::TFoot.into(),
        ElementKind::TableRow => Tag::TR.into(),
        ElementKind::HeaderCell {
            scope,
            row_span,
            col_span,
            has_id,
            headers,
        } => {
            let scope = match scope {
                HeaderScope::Col => TableHeaderScope::Column,
                HeaderScope::Row => TableHeaderScope::Row,
                HeaderScope::Both => TableHeaderScope::Both,
            };
            Tag::TH(scope)
                .with_id(has_id.then(|| ids.get(index)))
                .with_headers(headers.as_deref().map(|headers| header_ids(ids, headers)))
                .with_row_span(span(*row_span))
                .with_col_span(span(*col_span))
                .into()
        }
        ElementKind::DataCell {
            row_span,
            col_span,
            headers,
        } => Tag::TD
            .with_headers(headers.as_deref().map(|headers| header_ids(ids, headers)))
            .with_row_span(span(*row_span))
            .with_col_span(span(*col_span))
            .into(),
        ElementKind::Link => Tag::Link.into(),
    }
}

#[derive(Default)]
struct HeaderIds {
    // Consecutive rows often link to the same header IDs. Recompute on a
    // collision so the cache stays bounded independently of document size.
    slots: Vec<Option<(usize, TagId)>>,
}

impl HeaderIds {
    fn get(&mut self, index: usize) -> TagId {
        const SLOTS: usize = 64;
        if self.slots.is_empty() {
            self.slots.resize_with(SLOTS, || None);
        }
        let slot = &mut self.slots[(index ^ (index >> 6)) % SLOTS];
        if let Some((cached, id)) = slot
            && *cached == index
        {
            return id.clone();
        }
        let id = TagId::from(format!("TH{index}").into_bytes());
        *slot = Some((index, id.clone()));
        id
    }
}

fn header_ids<'a>(
    ids: &'a mut HeaderIds,
    headers: &'a [usize],
) -> impl Iterator<Item = TagId> + 'a {
    headers.iter().map(move |&index| ids.get(index))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_keep_structure_order_and_sorted_fallback_after_growing() {
        let mut document = crate::pdf::Document::new();
        let mut page = document.start_page();
        let mut surface = page.surface();
        let mut next = || {
            let id = surface.start_tagged(ContentTag::Other);
            surface.end_tagged();
            id
        };
        let far = ContentKey::Box(u32::MAX);
        let moved = ContentKey::Box(40);
        let mut leaves = Leaves::default();
        let moved_content = next();
        let moved_annotation = next();
        let far_content = next();
        let far_annotation = next();
        leaves.content(moved, moved_content);
        leaves.annotation(moved, moved_annotation);
        leaves.content(far, far_content);
        leaves.annotation(far, far_annotation);
        assert!(leaves.sparse.contains_key(&moved));

        let filler: Vec<_> = (0..11)
            .map(|index| {
                let id = next();
                leaves.content(ContentKey::Box(index), id);
                id
            })
            .collect();
        let later_content = next();
        let later_annotation = next();
        leaves.content(ContentKey::Box(42), later_content);
        leaves.annotation(ContentKey::Box(42), later_annotation);
        assert!(!leaves.sparse.contains_key(&moved));
        assert!(leaves.sparse.contains_key(&far));

        let moved_second_content = next();
        leaves.content(moved, moved_second_content);
        let structure = Structure {
            roots: vec![
                Kid::Annotations(moved),
                Kid::Content(moved),
                Kid::Content(moved),
            ],
            ..Structure::default()
        };
        let actual: Vec<_> = tag_tree(&structure, leaves, None)
            .children
            .into_iter()
            .map(|node| match node {
                Node::Leaf(id) => Some(id),
                Node::Group(_) => None,
            })
            .collect();
        let expected: Vec<_> = [moved_annotation, moved_content, moved_second_content]
            .into_iter()
            .chain(filler)
            .chain([later_content, far_content, later_annotation, far_annotation])
            .map(Some)
            .collect();
        assert_eq!(actual, expected);
    }
}
