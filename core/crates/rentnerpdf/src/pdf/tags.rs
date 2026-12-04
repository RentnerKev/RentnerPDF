//! Tagged PDF output: marked content for the display list's [`MarkSpan`]s
//! and the structure tree as krilla's tag tree. krilla's serialize settings
//! (tagging is on by default; PDF/UA-1 adds its validator) come from
//! [`crate::standard`].
//!
//! krilla requires every identifier it hands out to have exactly one parent
//! in the tag tree. The structure tree places every content key the painter
//! marks; keys it does not place (none, by construction) are appended to the
//! document element instead of failing the export.

use std::collections::BTreeMap;
use std::num::{NonZeroU16, NonZeroU32};

use krilla::geom::Rect;
use krilla::surface::Surface;
use krilla::tagging::{
    Artifact, ArtifactType, BBox, ContentTag, Identifier, Node, TableHeaderScope, Tag, TagGroup,
    TagId, TagKind, TagTree,
};

use crate::display::{ArtifactKind, ContentKey, ElementKind, Kid, Mark, MarkSpan, Structure};
use crate::ir::HeaderScope;
use crate::tagging::StandardRole;

/// The identifiers krilla returned for marked content and tagged
/// annotations, per content key in paint order.
#[derive(Default)]
pub(super) struct Leaves {
    content: BTreeMap<ContentKey, Vec<Identifier>>,
    annotations: BTreeMap<ContentKey, Vec<Identifier>>,
}

impl Leaves {
    pub(super) fn annotation(&mut self, key: ContentKey, id: Identifier) {
        self.annotations.entry(key).or_default().push(id);
    }
}

/// Opens and closes marked content along a page's items. Marked content
/// never spans a clip's push or pop, so it nests with the graphics state
/// saves and restores: the marker ends it before a clip boundary and starts
/// the same mark again before the next item that draws.
pub(super) struct Marker<'a> {
    spans: std::iter::Peekable<std::slice::Iter<'a, MarkSpan>>,
    /// The mark of the current span.
    current: Option<Mark>,
    open: bool,
    /// The page box, the bounding box of background artifacts.
    page: Option<Rect>,
}

impl<'a> Marker<'a> {
    pub(super) fn new(spans: &'a [MarkSpan], width: f32, height: f32) -> Self {
        Self {
            spans: spans.iter().peekable(),
            current: None,
            open: false,
            page: Rect::from_xywh(0.0, 0.0, width, height),
        }
    }

    /// Starts the marked content of item `index`, if a span starts there or
    /// its span was interrupted by a clip; ends it before a clip `boundary`.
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
            leaves.content.entry(key).or_default().push(id);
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
pub(super) fn tag_tree(structure: &Structure, mut leaves: Leaves, lang: Option<&str>) -> TagTree {
    let mut tree = TagTree::new().with_lang(lang.map(str::to_owned));
    for kid in &structure.roots {
        for node in nodes(structure, *kid, &mut leaves) {
            tree.push(node);
        }
    }
    // Content the structure does not place, so every identifier has its
    // parent (krilla fails the export otherwise).
    for (_, ids) in leaves.content.into_iter().chain(leaves.annotations) {
        for id in ids {
            tree.push(id);
        }
    }
    tree
}

/// The tag tree nodes of `kid`: an element's group (none for an empty
/// element other than a table row or cell) or a key's identifiers.
fn nodes(structure: &Structure, kid: Kid, leaves: &mut Leaves) -> Vec<Node> {
    match kid {
        Kid::Content(key) => identifiers(&mut leaves.content, key),
        Kid::Annotations(key) => identifiers(&mut leaves.annotations, key),
        Kid::Element(index) => {
            let Some(element) = structure.elements.get(index) else {
                return Vec::new();
            };
            let children: Vec<Node> = element
                .kids
                .iter()
                .flat_map(|kid| nodes(structure, *kid, leaves))
                .collect();
            let keep_empty = matches!(
                element.kind,
                ElementKind::TableRow
                    | ElementKind::HeaderCell { .. }
                    | ElementKind::DataCell { .. }
            );
            if children.is_empty() && !keep_empty {
                return Vec::new();
            }
            let mut tag = tag_kind(index, &element.kind, element.alt.as_deref());
            if let Some(lang) = &element.lang {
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
            vec![Node::Group(TagGroup::with_children(tag, children))]
        }
    }
}

fn identifiers(map: &mut BTreeMap<ContentKey, Vec<Identifier>>, key: ContentKey) -> Vec<Node> {
    map.remove(&key)
        .unwrap_or_default()
        .into_iter()
        .map(Node::Leaf)
        .collect()
}

fn span(value: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(value).filter(|span| span.get() > 1)
}

/// krilla's tag for an element kind.
fn tag_kind(index: usize, kind: &ElementKind, alt: Option<&str>) -> TagKind {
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
                Rect::from_ltrb(left, top, right, bottom).map(|rect| BBox::new(bounds.page, rect))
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
                .with_id(has_id.then(|| header_id(index)))
                .with_headers(headers.as_deref().map(header_ids))
                .with_row_span(span(*row_span))
                .with_col_span(span(*col_span))
                .into()
        }
        ElementKind::DataCell {
            row_span,
            col_span,
            headers,
        } => Tag::TD
            .with_headers(headers.as_deref().map(header_ids))
            .with_row_span(span(*row_span))
            .with_col_span(span(*col_span))
            .into(),
        ElementKind::Link => Tag::Link.into(),
    }
}

fn header_id(index: usize) -> TagId {
    TagId::from(format!("TH{index}").into_bytes())
}

fn header_ids(ids: &[usize]) -> impl Iterator<Item = TagId> {
    ids.iter().copied().map(header_id)
}
