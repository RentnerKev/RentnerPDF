//! Tagged PDF output: the serialize settings of a document's standards,
//! marked content for the display list's [`MarkSpan`]s and the structure
//! tree as krilla's tag tree.
//!
//! krilla requires every identifier it hands out to have exactly one parent
//! in the tag tree. The structure tree places every content key the painter
//! marks; keys it does not place (none, by construction) are appended to the
//! document element instead of failing the export.

use std::collections::BTreeMap;
use std::num::{NonZeroU16, NonZeroU32};

use krilla::SerializeSettings;
use krilla::configure::{Accessibility, ConfigurationBuilder, ValidationError, ValidationReport};
use krilla::geom::Rect;
use krilla::surface::Surface;
use krilla::tagging::{
    Artifact, ArtifactType, ContentTag, Identifier, ListNumbering, Node, TableHeaderScope, Tag,
    TagGroup, TagKind, TagTree,
};

use crate::display::{ArtifactKind, ContentKey, ElementKind, Kid, Mark, MarkSpan, Structure};
use crate::error::{Error, ErrorCode};
use crate::ir::{Document, HeaderScope};

/// krilla's settings for `document`: the defaults for untagged documents,
/// so their bytes do not change; tagging and the PDF/UA-1 validator for
/// tagged ones.
pub(super) fn settings(document: &Document) -> Result<SerializeSettings, Error> {
    let mut settings = SerializeSettings::default();
    if !document.is_tagged() {
        return Ok(settings);
    }
    settings.enable_tagging = true;
    let mut configuration = ConfigurationBuilder::new();
    if document.is_pdfua() {
        configuration = configuration.with_accessibility_validator(Accessibility::UA1);
    }
    settings.configuration = configuration.finish().map_err(|error| {
        Error::new(
            ErrorCode::Internal,
            format!("the PDF standards cannot be combined: {error:?}"),
        )
    })?;
    Ok(settings)
}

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

/// Opens and closes marked content along a page's items.
pub(super) struct Marker<'a> {
    spans: std::iter::Peekable<std::slice::Iter<'a, MarkSpan>>,
    open: bool,
    /// The page box, the bounding box of background artifacts.
    page: Option<Rect>,
}

impl<'a> Marker<'a> {
    pub(super) fn new(spans: &'a [MarkSpan], width: f32, height: f32) -> Self {
        Self {
            spans: spans.iter().peekable(),
            open: false,
            page: Rect::from_xywh(0.0, 0.0, width, height),
        }
    }

    /// Starts the marked content of item `index`, if a span starts there.
    pub(super) fn before(&mut self, index: usize, surface: &mut Surface<'_>, leaves: &mut Leaves) {
        let mut start = None;
        while let Some(span) = self.spans.next_if(|span| span.start <= index) {
            start = Some(span.mark);
        }
        let Some(mark) = start else {
            return;
        };
        self.end(surface);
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
            let mut tag = tag_kind(&element.kind, element.alt.as_deref());
            if let Some(lang) = &element.lang {
                tag = tag.with_lang(Some(lang.clone()));
            }
            if let Some(alt) = &element.alt
                && !matches!(element.kind, ElementKind::Figure)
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
fn tag_kind(kind: &ElementKind, alt: Option<&str>) -> TagKind {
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
        ElementKind::Span => Tag::Span.into(),
        ElementKind::List => Tag::L(ListNumbering::None).into(),
        ElementKind::ListItem => Tag::LI.into(),
        ElementKind::Label => Tag::Lbl.into(),
        ElementKind::ListBody => Tag::LBody.into(),
        ElementKind::Figure => Tag::Figure(alt.map(str::to_owned)).into(),
        ElementKind::Table => Tag::Table.into(),
        ElementKind::TableHead => Tag::THead.into(),
        ElementKind::TableBody => Tag::TBody.into(),
        ElementKind::TableFoot => Tag::TFoot.into(),
        ElementKind::TableRow => Tag::TR.into(),
        ElementKind::HeaderCell {
            scope,
            row_span,
            col_span,
        } => {
            let scope = match scope {
                HeaderScope::Col => TableHeaderScope::Column,
                HeaderScope::Row => TableHeaderScope::Row,
                HeaderScope::Both => TableHeaderScope::Both,
            };
            Tag::TH(scope)
                .with_row_span(span(*row_span))
                .with_col_span(span(*col_span))
                .into()
        }
        ElementKind::DataCell { row_span, col_span } => Tag::TD
            .with_row_span(span(*row_span))
            .with_col_span(span(*col_span))
            .into(),
        ElementKind::Link => Tag::Link.into(),
    }
}

/// The error for krilla's report of what keeps the document from its
/// standard: the first problem, described.
pub(super) fn validation_error(report: &ValidationReport) -> Error {
    let detail = report.first().map_or_else(
        || "unknown problem".to_owned(),
        |(error, _)| describe(error),
    );
    let more = report.len().saturating_sub(1);
    let message = if more == 0 {
        format!("the PDF does not meet its standard: {detail}")
    } else {
        format!("the PDF does not meet its standard: {detail} (and {more} more problems)")
    };
    Error::new(ErrorCode::StandardViolation, message)
}

fn describe(error: &ValidationError) -> String {
    match error {
        ValidationError::ContainsNotDefGlyph(_, _, text) => {
            format!("no font has a glyph for {text:?}; register a font that covers it")
        }
        ValidationError::NoCodepointMapping(..) | ValidationError::InvalidCodepointMapping(..) => {
            "a glyph does not map to a character".to_owned()
        }
        ValidationError::RestrictedLicense(_) => {
            "a font's license does not allow embedding it".to_owned()
        }
        ValidationError::NoDocumentTitle => "the document has no title".to_owned(),
        ValidationError::NoDocumentLanguage => "the document has no language".to_owned(),
        ValidationError::MissingAltText(_) => "a figure has no alt text".to_owned(),
        ValidationError::MissingHeadingTitle => "a heading has no text".to_owned(),
        ValidationError::MissingAnnotationAltText(_) => "a link has no description".to_owned(),
        ValidationError::EmbeddedPDF(_) => "embedded PDF pages (letterheads)".to_owned(),
        other => format!("{other:?}"),
    }
}
