//! Tagged PDF: the logical structure of a document.
//!
//! By default a PDF file consists of drawing instructions only; a table is a number of
//! rectangles that happen to surround lines of text. A *tag tree* adds the structure that
//! assistive technology and the standards PDF/UA and PDF/A-a ask for: headings, paragraphs,
//! lists, tables and figures, in reading order.
//!
//! A [`TagTree`] consists of [`TagGroup`]s, each with a [`TagKind`] and children, and of
//! [`Identifier`] leaves. A leaf stands for a piece of page content or an annotation:
//!
//! - [`Surface::start_tagged`] returns the identifier of the content that is drawn until
//!   [`Surface::end_tagged`]. Marked content cannot be nested.
//! - [`Page::add_tagged_annotation`] returns the identifier of an annotation. A link
//!   annotation belongs into a group of kind [`TagKind::Link`], next to the content of the link.
//!
//! Every identifier needs exactly one parent in the tree; export fails otherwise. Set the
//! finished tree with [`Document::set_tag_tree`]. Tagging is on by default
//! ([`SerializeSettings::enable_tagging`](crate::pdf::SerializeSettings::enable_tagging)) and
//! required by the validators for PDF/UA and PDF/A-a; without it, identifiers are inert and
//! the tree is ignored.
//!
//! The tags of this crate cover the structure elements of PDF 1.7 and 2.0 with the attributes
//! that are needed to describe documents: the global attributes (id, language, alternate
//! text, expansion, actual text), the title and level of headings, list numbering, the
//! attributes of table cells and tables, and the size and bounding box of tables, cells,
//! figures and formulas. Layout attributes beyond these are not available.
//!
//! The PDF version decides how tags are written: a tag that the version does not know is
//! written as a paragraph, PDF 2.0 documents get the standard structure namespace, and the
//! elements that PDF 1.7 does not have (`Title`, `Strong`, `Em`, headings above level 6) are
//! mapped to standard elements with the role map.
//!
//! [`Surface::start_tagged`]: crate::pdf::Surface::start_tagged
//! [`Surface::end_tagged`]: crate::pdf::Surface::end_tagged
//! [`Page::add_tagged_annotation`]: crate::pdf::Page::add_tagged_annotation
//! [`Document::set_tag_tree`]: crate::pdf::Document::set_tag_tree

mod tag;

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::num::NonZeroU32;

pub use tag::*;

use crate::geometry::Rect;
use crate::geometry::matrix::Bounds;
use crate::pdf::configure::{PdfVersion, ValidationError, VersionedFeature};
use crate::pdf::error::{Error, Result};
use crate::pdf::page::page_root_transform;
use crate::pdf::serialize::{Section, Serializer};
use crate::pdf::writer::integer::IntegerBuffer;
use crate::pdf::writer::types::{StructRole, StructRole2};
use crate::pdf::writer::writers::{PropertyList, StructElement};
use crate::pdf::writer::{Chunk, Finish, Name, Ref, Str, TextStr};

/// An artifact that is not part of the logical structure of the document.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub struct Artifact {
    /// The type of the artifact.
    pub kind: ArtifactType,
    /// The bounding box that encloses the visual content of the artifact. PDF 1.7 requires
    /// it for background artifacts.
    pub bbox: Option<Rect>,
}

impl Artifact {
    /// An artifact with a type and an optional bounding box.
    pub fn new(kind: ArtifactType, bbox: Option<Rect>) -> Self {
        Self { kind, bbox }
    }

    /// An artifact with a type and no bounding box.
    pub fn with_kind(kind: ArtifactType) -> Self {
        Self::new(kind, None)
    }

    /// Whether the artifact is written with a property list.
    pub(crate) fn requires_properties(self, version: PdfVersion) -> bool {
        self.bbox.is_some()
            || self
                .kind
                .map_pdf_version(version)
                .to_pdf_artifact_type()
                .is_some()
    }

    /// Whether the artifact needs a bounding box. PDF 1.7 requires one for backgrounds;
    /// PDF 2.0 lifts the requirement.
    pub(crate) fn requires_bbox(self, version: PdfVersion) -> bool {
        self.kind == ArtifactType::Background && version == PdfVersion::Pdf17
    }
}

/// A type of artifact.
#[derive(Copy, Clone, Debug, PartialEq, Default)]
pub enum ArtifactType {
    /// The header of a page.
    Header,
    /// The footer of a page.
    Footer,
    /// Text in the back- or foreground of all pages.
    Watermark,
    /// Page numbers.
    PageNumber,
    /// Numbering before lines.
    LineNumber,
    /// Areas where content was removed.
    Redaction,
    /// Bates numbering.
    Bates,
    /// Other artifacts that arise from pagination.
    PaginationOther,
    /// Purely cosmetic typographical or design elements.
    Layout,
    /// Page artifacts, such as cut marks or colour bars.
    Page,
    /// The background of a page or a graphical element.
    Background,
    /// Any other artifact.
    #[default]
    Other,
}

impl ArtifactType {
    /// The type the PDF version has: newer ones are written as older ones.
    pub(crate) fn map_pdf_version(self, version: PdfVersion) -> Self {
        match self {
            Self::PageNumber | Self::LineNumber | Self::Redaction | Self::Bates
                if version < PdfVersion::Pdf20 =>
            {
                Self::PaginationOther
            }
            Self::Header | Self::Footer | Self::Watermark if version < PdfVersion::Pdf17 => {
                Self::PaginationOther
            }
            Self::Background if version < PdfVersion::Pdf17 => Self::Other,
            _ => self,
        }
    }

    fn to_pdf_artifact_type(self) -> Option<crate::pdf::writer::types::ArtifactType> {
        use crate::pdf::writer::types::ArtifactType as Pdf;
        match self {
            Self::Header
            | Self::Footer
            | Self::Watermark
            | Self::PageNumber
            | Self::LineNumber
            | Self::Redaction
            | Self::Bates
            | Self::PaginationOther => Some(Pdf::Pagination),
            Self::Layout => Some(Pdf::Layout),
            Self::Page => Some(Pdf::Page),
            Self::Background => Some(Pdf::Background),
            Self::Other => None,
        }
    }

    fn to_pdf_artifact_subtype(self) -> Option<crate::pdf::writer::types::ArtifactSubtype> {
        use crate::pdf::writer::types::ArtifactSubtype as Pdf;
        match self {
            Self::Header => Some(Pdf::Header),
            Self::Footer => Some(Pdf::Footer),
            Self::Watermark => Some(Pdf::Watermark),
            Self::PageNumber => Some(Pdf::PageNumber),
            Self::LineNumber => Some(Pdf::LineNumber),
            Self::Redaction => Some(Pdf::Redaction),
            Self::Bates => Some(Pdf::Bates),
            _ => None,
        }
    }
}

/// A language identifier as in RFC 3066. It is not validated.
pub type Lang<'a> = &'a str;
/// An alternate text that describes an element in natural language.
pub type Alt<'a> = &'a str;
/// The text that content actually stands for, for example a hyphenated word without hyphens.
pub type ActualText<'a> = &'a str;
/// The expanded form of an abbreviation.
pub type Expanded<'a> = &'a str;

/// A content tag, which marks the content that is drawn between `start_tagged` and
/// `end_tagged`.
#[derive(Clone, Copy, Debug)]
pub enum ContentTag<'a> {
    /// Content that is not part of the logical structure, such as headers, footers and
    /// backgrounds. An artifact has no identifier to place in the tag tree.
    Artifact(Artifact),
    /// Text with specific properties. A span should be at most one line long.
    Span(SpanTag<'a>),
    /// Anything that is neither a span nor an artifact: paths, images or mixed content.
    Other,
}

impl ContentTag<'_> {
    pub(crate) fn name(&self) -> Name<'static> {
        match self {
            Self::Artifact(_) => Name(b"Artifact"),
            Self::Span(_) => Name(b"Span"),
            Self::Other => Name(b"P"),
        }
    }

    /// Writes the property list of the marked content. `page_height` is the height of the page
    /// that flips the bounding box of an artifact.
    pub(crate) fn write_properties(
        &self,
        version: PdfVersion,
        mut properties: PropertyList<'_>,
        page_height: f32,
    ) {
        match self {
            Self::Artifact(artifact) => {
                let kind = artifact.kind.map_pdf_version(version);
                let mut props = properties.artifact();
                if let Some(bounds) = artifact.bbox.and_then(Bounds::from_rect) {
                    let flipped = bounds.transform(page_root_transform(page_height));
                    props.bounding_box(flipped.pdf_rect());
                }
                if version >= PdfVersion::Pdf17 {
                    if kind == ArtifactType::Header {
                        props.attached([crate::pdf::writer::types::ArtifactAttachment::Top]);
                    }
                    if kind == ArtifactType::Footer {
                        props.attached([crate::pdf::writer::types::ArtifactAttachment::Bottom]);
                    }
                    if let Some(subtype) = kind.to_pdf_artifact_subtype() {
                        props.subtype(subtype);
                    }
                }
                if let Some(kind) = kind.to_pdf_artifact_type() {
                    props.kind(kind);
                }
            }
            Self::Span(span) => {
                if let Some(lang) = span.lang {
                    properties.pair(Name(b"Lang"), TextStr(lang));
                }
                if let Some(alt) = span.alt_text
                    && version >= PdfVersion::Pdf15
                {
                    properties.pair(Name(b"Alt"), TextStr(alt));
                }
                if let Some(expanded) = span.expanded {
                    properties.pair(Name(b"E"), TextStr(expanded));
                }
                if let Some(actual) = span.actual_text
                    && version >= PdfVersion::Pdf15
                {
                    properties.actual_text(TextStr(actual));
                }
            }
            Self::Other => {}
        }
    }
}

/// A span tag.
#[derive(Clone, Copy, Debug)]
pub struct SpanTag<'a> {
    /// The language of the text.
    pub lang: Option<Lang<'a>>,
    /// An alternate text that describes the text, for example of a star symbol.
    pub alt_text: Option<Alt<'a>>,
    /// The expanded form of an abbreviation.
    pub expanded: Option<Expanded<'a>>,
    /// The text that the glyphs actually stand for; a hyphenated `row-` can be copied without
    /// the hyphen.
    pub actual_text: Option<ActualText<'a>>,
}

impl<'a> SpanTag<'a> {
    /// An empty span tag.
    pub fn empty() -> Self {
        Self {
            lang: None,
            alt_text: None,
            expanded: None,
            actual_text: None,
        }
    }

    /// Sets [`SpanTag::lang`].
    pub fn with_lang(mut self, lang: Option<&'a str>) -> Self {
        self.lang = lang;
        self
    }

    /// Sets [`SpanTag::alt_text`].
    pub fn with_alt_text(mut self, alt_text: Option<&'a str>) -> Self {
        self.alt_text = alt_text;
        self
    }

    /// Sets [`SpanTag::expanded`].
    pub fn with_expanded(mut self, expanded: Option<&'a str>) -> Self {
        self.expanded = expanded;
        self
    }

    /// Sets [`SpanTag::actual_text`].
    pub fn with_actual_text(mut self, actual_text: Option<&'a str>) -> Self {
        self.actual_text = actual_text;
        self
    }
}

/// Where an identifier points to.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum IdentifierType {
    /// Marked content of a page.
    Page { page_index: usize, mcid: u32 },
    /// An annotation of a page.
    Annotation {
        page_index: usize,
        annotation_index: usize,
    },
    /// Marked content in a form XObject that a layer of a page became.
    XObject {
        page_index: usize,
        tag: u32,
        mcid: u32,
    },
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) enum IdentifierInner {
    Real(IdentifierType),
    Dummy,
}

/// An identifier of page content or an annotation. It is a leaf of a tag tree.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct Identifier(pub(crate) IdentifierInner);

impl Identifier {
    pub(crate) fn new(identifier: IdentifierType) -> Self {
        Self(IdentifierInner::Real(identifier))
    }

    pub(crate) fn dummy() -> Self {
        Self(IdentifierInner::Dummy)
    }
}

impl TagKind {
    /// Writes the role of the structure element.
    fn write_kind(&self, element: &mut StructElement<'_>, ser: &mut Serializer) {
        let version = ser.settings.pdf_version();
        if version < self.minimum_version() {
            // A version that does not have the element writes a paragraph.
            element.kind(StructRole::P);
            return;
        }
        match self {
            Self::Part(_) => write_compat(ser, element, StructRole2::Part),
            Self::Article(_) => element.kind(StructRole::Art).into_unit(),
            Self::Section(_) => write_compat(ser, element, StructRole2::Sect),
            Self::Div(_) => write_compat(ser, element, StructRole2::Div),
            Self::BlockQuote(_) => element.kind(StructRole::BlockQuote).into_unit(),
            Self::Caption(_) => write_compat(ser, element, StructRole2::Caption),
            Self::TOC(_) => element.kind(StructRole::TOC).into_unit(),
            Self::TOCI(_) => element.kind(StructRole::TOCI).into_unit(),
            Self::Index(_) => element.kind(StructRole::Index).into_unit(),
            Self::P(_) => write_compat(ser, element, StructRole2::P),
            Self::L(_) => write_compat(ser, element, StructRole2::L),
            Self::LI(_) => write_compat(ser, element, StructRole2::LI),
            Self::Lbl(_) => write_compat(ser, element, StructRole2::Lbl),
            Self::LBody(_) => write_compat(ser, element, StructRole2::LBody),
            Self::Table(_) => write_compat(ser, element, StructRole2::Table),
            Self::TR(_) => write_compat(ser, element, StructRole2::TR),
            Self::TH(_) => write_compat(ser, element, StructRole2::TH),
            Self::TD(_) => write_compat(ser, element, StructRole2::TD),
            Self::THead(_) => write_compat(ser, element, StructRole2::THead),
            Self::TBody(_) => write_compat(ser, element, StructRole2::TBody),
            Self::TFoot(_) => write_compat(ser, element, StructRole2::TFoot),
            Self::Span(_) => write_compat(ser, element, StructRole2::Span),
            Self::InlineQuote(_) => element.kind(StructRole::Quote).into_unit(),
            Self::Note(_) => element.kind(StructRole::Note).into_unit(),
            Self::Reference(_) => element.kind(StructRole::Reference).into_unit(),
            Self::BibEntry(_) => element.kind(StructRole::BibEntry).into_unit(),
            Self::Code(_) => element.kind(StructRole::Code).into_unit(),
            Self::Link(_) => write_compat(ser, element, StructRole2::Link),
            Self::Annot(_) => write_compat(ser, element, StructRole2::Annot),
            Self::Figure(_) => write_compat(ser, element, StructRole2::Figure),
            Self::Formula(_) => write_compat(ser, element, StructRole2::Formula),
            Self::Form(_) => write_compat(ser, element, StructRole2::Form),
            Self::NonStruct(_) => write_compat(ser, element, StructRole2::NonStruct),
            // Custom roles that the role map registers.
            Self::Datetime(_) => write_custom(ser, element, Name(b"Datetime")),
            Self::Terms(_) => write_custom(ser, element, Name(b"Terms")),
            // PDF 2.0 roles that the role map registers for older versions.
            Self::Title(_) => write_role_mapped(ser, element, StructRole2::Title),
            Self::Strong(_) => write_role_mapped(ser, element, StructRole2::Strong),
            Self::Em(_) => write_role_mapped(ser, element, StructRole2::Em),
            Self::Hn(tag) => {
                let role = StructRole2::Heading(tag.level());
                if version < PdfVersion::Pdf20 {
                    // Levels above the ones PDF 1.7 has are registered in the role map.
                    if role.compatibility_1_7().into_pdf_1_7().is_none() {
                        ser.custom_heading_roles.insert(tag.level());
                    }
                    element.custom_kind(role.to_name(&mut [0; 6]));
                } else {
                    element.kind_2(role, ser.ssn_ref);
                }
            }
        }
    }

    fn minimum_version(&self) -> PdfVersion {
        match self {
            // Table groups are new in PDF 1.5.
            Self::THead(_) | Self::TBody(_) | Self::TFoot(_) | Self::Annot(_) => PdfVersion::Pdf15,
            _ => PdfVersion::Pdf14,
        }
    }

    fn should_have_alt(&self) -> bool {
        matches!(self, Self::Figure(_) | Self::Formula(_))
    }

    fn can_have_title(&self) -> bool {
        matches!(self, Self::Hn(_))
    }
}

/// The result of the setters of the struct element writer, dropped.
trait IntoUnit {
    fn into_unit(self);
}

impl<T> IntoUnit for T {
    fn into_unit(self) {}
}

/// A PDF 2.0 document gets the PDF 2.0 role in the standard namespace; older ones get a
/// compatible PDF 1.7 role.
fn write_compat(ser: &Serializer, element: &mut StructElement<'_>, role: StructRole2) {
    if ser.settings.pdf_version() < PdfVersion::Pdf20 {
        element.kind(role.compatibility_1_7().role());
    } else {
        element.kind_2(role, ser.ssn_ref);
    }
}

/// A PDF 2.0 document gets the PDF 2.0 role; older ones get the name of the role, which the
/// role map maps to a PDF 1.7 role.
fn write_role_mapped(ser: &Serializer, element: &mut StructElement<'_>, role: StructRole2) {
    if ser.settings.pdf_version() < PdfVersion::Pdf20 {
        element.custom_kind(role.to_name(&mut [0; 6]));
    } else {
        element.kind_2(role, ser.ssn_ref);
    }
}

/// A custom role that the role map registers; PDF 2.0 documents also name the custom namespace.
fn write_custom(ser: &Serializer, element: &mut StructElement<'_>, name: Name<'_>) {
    element.custom_kind(name);
    if ser.settings.pdf_version() >= PdfVersion::Pdf20 {
        element.namespace(ser.custom_ns_ref);
    }
}

/// A node of a tag tree.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// A group node.
    Group(TagGroup),
    /// A leaf node.
    Leaf(Identifier),
}

impl From<TagGroup> for Node {
    fn from(value: TagGroup) -> Self {
        Self::Group(value)
    }
}

impl From<Identifier> for Node {
    fn from(value: Identifier) -> Self {
        Self::Leaf(value)
    }
}

/// What a serialized child is: a structure element or a content identifier.
#[derive(Clone, Copy)]
enum Child {
    Element(Ref),
    Content(IdentifierType),
}

/// A tag group: a tag and its children.
#[derive(Debug, Clone, PartialEq)]
pub struct TagGroup {
    /// The tag of the group.
    pub tag: TagKind,
    /// The children of the group.
    pub children: Vec<Node>,
}

impl TagGroup {
    /// A group with a tag and no children.
    pub fn new(tag: impl Into<TagKind>) -> Self {
        Self {
            tag: tag.into(),
            children: Vec::new(),
        }
    }

    /// A group with a tag and children.
    pub fn with_children(tag: impl Into<TagKind>, children: Vec<Node>) -> Self {
        Self {
            tag: tag.into(),
            children,
        }
    }

    /// Appends a child.
    pub fn push(&mut self, child: impl Into<Node>) {
        self.children.push(child.into());
    }
}

/// The parent of every identifier that the tag tree places, for the parent tree.
#[derive(Default)]
pub(crate) struct ParentMap {
    /// The parents of the marked content of each page, indexed by marked-content id.
    pages: Vec<Vec<Option<Ref>>>,
    /// The parents of the marked content of the form XObjects, by tag number.
    xobjects: std::collections::HashMap<u32, Vec<Option<Ref>>>,
}

impl ParentMap {
    fn insert(slots: &mut Vec<Option<Ref>>, mcid: u32, parent: Ref) -> bool {
        let index = mcid as usize;
        if slots.len() <= index {
            slots.resize(index + 1, None);
        }
        slots[index].replace(parent).is_none()
    }

    pub(crate) fn page(&self, page_index: usize, mcid: u32) -> Option<Ref> {
        self.pages.get(page_index)?.get(mcid as usize).copied()?
    }

    pub(crate) fn xobject(&self, tag: u32, mcid: u32) -> Option<Ref> {
        self.xobjects.get(&tag)?.get(mcid as usize).copied()?
    }
}

/// What the serialization of the tag tree collects.
pub(crate) struct StructureWriter {
    pub(crate) parents: ParentMap,
    id_tree: BTreeMap<TagId, Ref>,
    /// The next number of a note, which gets an id automatically.
    note_id: u32,
    elements: Chunk,
}

impl TagGroup {
    fn serialize(
        &self,
        ser: &mut Serializer,
        state: &mut StructureWriter,
        parent: Ref,
    ) -> Result<Ref> {
        let reference = ser.new_ref();
        let mut children = Vec::with_capacity(self.children.len());
        for child in &self.children {
            match child {
                Node::Group(group) => {
                    children.push(Child::Element(group.serialize(ser, state, reference)?));
                }
                Node::Leaf(Identifier(IdentifierInner::Real(identifier))) => {
                    children.push(Child::Content(*identifier));
                }
                Node::Leaf(Identifier(IdentifierInner::Dummy)) => {}
            }
        }

        let tag = self.tag.as_any();
        let version = ser.settings.pdf_version();
        // The element is written into the shared chunk, so the registrations that need the
        // serializer happen first.
        if self.tag.can_have_title() && tag.title().is_none_or(str::is_empty) {
            ser.register_validation_error(ValidationError::MissingHeadingTitle);
        }
        if self.tag.should_have_alt() && tag.alt_text().is_none_or(str::is_empty) {
            ser.register_validation_error(ValidationError::MissingAltText(tag.location));
        }
        let mut element = state.elements.struct_element(reference);
        self.tag.write_kind(&mut element, ser);
        element.parent(parent);

        let mut note_id = None;
        if let Some(id) = tag.id() {
            match state.id_tree.entry(id.clone()) {
                Entry::Vacant(vacant) => {
                    element.id(Str(id.as_bytes()));
                    vacant.insert(reference);
                }
                Entry::Occupied(_) => return Err(Error::DuplicateTagId(id.clone(), tag.location)),
            }
        } else if matches!(self.tag, TagKind::Note(_)) {
            // Notes are numbered; the `U` prefix of the ids that callers choose keeps the
            // two apart.
            let mut id = Vec::with_capacity(12);
            id.extend_from_slice(b"Note ");
            id.extend_from_slice(IntegerBuffer::default().format_unsigned(state.note_id));
            element.id(Str(&id));
            note_id = Some(TagId(id));
            state.note_id += 1;
        }
        if let Some(id) = note_id {
            state.id_tree.insert(id, reference);
        }

        // The attributes are written in the order of their ordinals: language, alternate
        // text, expansion, actual text and title.
        if let Some(lang) = tag.lang()
            && version >= PdfVersion::Pdf14
        {
            element.lang(TextStr(lang));
        }
        if let Some(alt) = tag.alt_text() {
            element.alt(TextStr(alt));
        }
        if let Some(expanded) = tag.expanded()
            && version >= PdfVersion::Pdf15
        {
            element.expanded(TextStr(expanded));
        }
        if let Some(actual) = tag.actual_text() {
            element.actual_text(TextStr(actual));
        }
        if let Some(title) = tag.title() {
            element.title(TextStr(title));
        }

        write_attributes(ser, &mut element, tag, version);
        write_children(ser, &mut element, reference, children, &mut state.parents)?;
        element.finish();
        Ok(reference)
    }

    fn validate(&self, id_tree: &BTreeMap<TagId, Ref>) -> Result<()> {
        if let Some(headers) = self.tag.headers() {
            for id in headers {
                if !id_tree.contains_key(id) {
                    return Err(Error::UnknownTagId(id.clone(), self.tag.location()));
                }
            }
        }
        for child in &self.children {
            if let Node::Group(group) = child {
                group.validate(id_tree)?;
            }
        }
        Ok(())
    }
}

/// Writes the attribute objects of a structure element: list, table and layout attributes.
/// An attribute object is only written if the version has one of its attributes.
fn write_attributes(
    ser: &mut Serializer,
    element: &mut StructElement<'_>,
    tag: &AnyTag,
    version: PdfVersion,
) {
    let Some(details) = tag.details.as_deref() else {
        return;
    };
    let scope_version = VersionedFeature::TableHeaderScope.minimum_pdf_version();
    let has_list = details.numbering.is_some();
    let has_table = (details.summary.is_some() && version >= PdfVersion::Pdf17)
        || (details.scope.is_some() && version >= scope_version)
        || (details.headers.is_some() && version >= PdfVersion::Pdf15)
        || details.row_span.is_some()
        || details.col_span.is_some();
    let has_layout = details.bbox.is_some() || details.width.is_some() || details.height.is_some();
    // A row scope needs the version of the attribute, because the cell is ambiguous without it.
    if details.scope == Some(TableHeaderScope::Row) && version < scope_version {
        ser.register_validation_error(ValidationError::RequiresNewerPdfVersion(
            VersionedFeature::TableHeaderScope,
            tag.location,
        ));
    }
    if !(has_list || has_table || has_layout) {
        return;
    }

    let mut attributes = element.attributes();
    if let Some(numbering) = details.numbering {
        attributes.push().list().list_numbering(numbering.to_pdf());
    }
    if has_table {
        let mut table = attributes.push().table();
        if let Some(summary) = &details.summary
            && version >= PdfVersion::Pdf17
        {
            table.summary(TextStr(summary));
        }
        if let Some(scope) = details.scope
            && version >= scope_version
        {
            table.scope(scope.to_pdf());
        }
        if let Some(headers) = &details.headers
            && version >= PdfVersion::Pdf15
        {
            table
                .headers()
                .items(headers.iter().map(|id| Str(id.as_bytes())));
        }
        if let Some(span) = details.row_span {
            table.row_span(span_value(span));
        }
        if let Some(span) = details.col_span {
            table.col_span(span_value(span));
        }
    }
    if has_layout {
        let mut layout = attributes.push().layout();
        if let Some(BBox { page_idx, rect }) = details.bbox {
            match ser.page_infos.get(page_idx).map(|page| page.surface_height) {
                Some(height) => {
                    if let Some(bounds) = Bounds::from_rect(rect) {
                        layout.bbox(bounds.transform(page_root_transform(height)).pdf_rect());
                    }
                }
                None => ser.report_misuse("a tag has a bounding box on a page that does not exist"),
            }
        }
        if let Some(width) = details.width {
            layout.width(width);
        }
        if let Some(height) = details.height {
            layout.height(height);
        }
    }
}

fn span_value(span: NonZeroU32) -> i32 {
    i32::try_from(span.get()).unwrap_or(i32::MAX)
}

/// Writes the children of a structure element and the page its content is on.
fn write_children(
    ser: &mut Serializer,
    element: &mut StructElement<'_>,
    parent: Ref,
    children: Vec<Child>,
    parents: &mut ParentMap,
) -> Result<()> {
    // `/Pg` names the page of the first marked content; content of the same page is written
    // as its id only, content of other pages as a full reference.
    let mut struct_page = None;
    let mut kids = element.children();
    for child in children {
        match child {
            Child::Element(reference) => {
                kids.struct_element(reference);
            }
            Child::Content(IdentifierType::Page { page_index, mcid }) => {
                let Some(page) = ser.page_infos.get(page_index) else {
                    return Err(Error::Usage(
                        "the tag tree has an identifier of a page that does not exist",
                    ));
                };
                let page_ref = page.reference;
                if struct_page.is_none() {
                    struct_page = Some(page_ref);
                }
                let slots = grow(&mut parents.pages, page_index);
                if !ParentMap::insert(slots, mcid, parent) {
                    return Err(Error::Usage("an identifier appears twice in the tag tree"));
                }
                let mcid = i32::try_from(mcid).unwrap_or(i32::MAX);
                if struct_page == Some(page_ref) {
                    kids.marked_content_id(mcid);
                } else {
                    kids.marked_content_ref()
                        .marked_content_id(mcid)
                        .page(page_ref);
                }
            }
            Child::Content(IdentifierType::Annotation {
                page_index,
                annotation_index,
            }) => {
                let Some(page) = ser.page_infos.get_mut(page_index) else {
                    return Err(Error::Usage(
                        "the tag tree has an identifier of a page that does not exist",
                    ));
                };
                let page_ref = page.reference;
                let Some(annotation) = page.annotations.get_mut(annotation_index) else {
                    return Err(Error::Usage(
                        "the tag tree has an identifier of an annotation that does not exist",
                    ));
                };
                if annotation.parent.replace(parent).is_some() {
                    return Err(Error::Usage("an identifier appears twice in the tag tree"));
                }
                kids.object_ref()
                    .page(page_ref)
                    .object(annotation.reference);
            }
            Child::Content(IdentifierType::XObject {
                page_index,
                tag,
                mcid,
            }) => {
                let Some(page) = ser.page_infos.get(page_index) else {
                    return Err(Error::Usage(
                        "the tag tree has an identifier of a page that does not exist",
                    ));
                };
                let page_ref = page.reference;
                let Some(&stream) = ser.xobject_tag_refs.get(&tag) else {
                    return Err(Error::Usage(
                        "the tag tree has an identifier of content that was not drawn",
                    ));
                };
                let slots = parents.xobjects.entry(tag).or_default();
                if !ParentMap::insert(slots, mcid, parent) {
                    return Err(Error::Usage("an identifier appears twice in the tag tree"));
                }
                kids.marked_content_ref()
                    .marked_content_id(i32::try_from(mcid).unwrap_or(i32::MAX))
                    .page(page_ref)
                    .stream(stream);
            }
        }
    }
    kids.finish();
    if let Some(page) = struct_page {
        element.page(page);
    }
    Ok(())
}

fn grow<T: Default>(list: &mut Vec<T>, index: usize) -> &mut T {
    if list.len() <= index {
        list.resize_with(index + 1, T::default);
    }
    &mut list[index]
}

/// A tag tree.
#[derive(Default)]
pub struct TagTree {
    /// The children of the tree.
    pub children: Vec<Node>,
    /// The language of the document element that the tree is wrapped in.
    pub lang: Option<String>,
}

impl From<Vec<Node>> for TagTree {
    fn from(children: Vec<Node>) -> Self {
        Self {
            children,
            lang: None,
        }
    }
}

impl TagTree {
    /// An empty tag tree.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the `/Lang` of the document structure element that the tree is wrapped in. It
    /// is distinct from the language of the catalog that
    /// [`Metadata::language`](crate::pdf::metadata::Metadata::language) sets.
    pub fn with_lang(mut self, lang: Option<String>) -> Self {
        self.lang = lang;
        self
    }

    /// Appends a child.
    pub fn push(&mut self, child: impl Into<Node>) {
        self.children.push(child.into());
    }

    fn serialize(
        &self,
        ser: &mut Serializer,
        state: &mut StructureWriter,
        struct_tree: Ref,
    ) -> Result<Ref> {
        let root = ser.new_ref();
        let mut children = Vec::with_capacity(self.children.len());
        for child in &self.children {
            match child {
                Node::Group(group) => {
                    children.push(Child::Element(group.serialize(ser, state, root)?));
                }
                Node::Leaf(Identifier(IdentifierInner::Real(identifier))) => {
                    children.push(Child::Content(*identifier));
                }
                Node::Leaf(Identifier(IdentifierInner::Dummy)) => {}
            }
        }
        let mut element = state.elements.indirect(root).start::<StructElement>();
        write_compat(ser, &mut element, StructRole2::Document);
        element.parent(struct_tree);
        if let Some(lang) = &self.lang
            && ser.settings.pdf_version() >= PdfVersion::Pdf14
        {
            element.lang(TextStr(lang));
        }
        write_children(ser, &mut element, root, children, &mut state.parents)?;
        element.finish();
        Ok(root)
    }

    fn validate(&self, id_tree: &BTreeMap<TagId, Ref>) -> Result<()> {
        for child in &self.children {
            if let Node::Group(group) = child {
                group.validate(id_tree)?;
            }
        }
        Ok(())
    }
}

/// What a `/StructParents` number refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StructParent {
    /// A page with the given number of marked-content sequences.
    Page { index: usize, mcids: u32 },
    /// An annotation: the page and the index of the annotation on it.
    Annotation { page: usize, index: usize },
    /// The form XObject of a layer, with the given number of marked-content sequences.
    XObject { tag: u32, mcids: u32 },
}

impl Serializer {
    /// Writes the structure tree, if the document has a tag tree. Without one, a validation
    /// error is registered.
    pub(crate) fn serialize_tag_tree(&mut self) -> Result<()> {
        let Some(tree) = self.tag_tree.take() else {
            self.register_validation_error(ValidationError::MissingTagging);
            return Ok(());
        };
        let struct_parents = std::mem::take(&mut self.struct_parents);
        let mut state = StructureWriter {
            parents: ParentMap::default(),
            id_tree: BTreeMap::new(),
            note_id: 1,
            elements: self.new_chunk(),
        };
        let struct_tree_ref = self.new_ref();
        let document = tree.serialize(self, &mut state, struct_tree_ref)?;
        tree.validate(&state.id_tree)?;

        let mut chunk = self.new_chunk();
        let mut parent_lists = Vec::new();
        let mut namespaces = Vec::new();
        let version = self.settings.pdf_version();
        {
            let mut root = chunk
                .indirect(struct_tree_ref)
                .start::<crate::pdf::writer::writers::StructTreeRoot>();
            if version < PdfVersion::Pdf20 {
                let mut role_map = root.role_map();
                // Custom structure elements.
                role_map.insert(Name(b"Datetime"), StructRole::Span);
                role_map.insert(Name(b"Terms"), StructRole::Part);
                // PDF 2.0 elements, which older versions know by a role.
                role_map.insert(Name(b"Title"), StructRole::P);
                role_map.insert(Name(b"Strong"), StructRole::Span);
                role_map.insert(Name(b"Em"), StructRole::Span);
                for level in &self.custom_heading_roles {
                    let role = StructRole2::Heading(*level);
                    role_map.insert(role.to_name(&mut [0; 6]), StructRole::P);
                }
            } else {
                let mut array = root.namespaces();
                array.item(self.ssn_ref);
                namespaces.push(Namespace::Standard);
                array.item(self.custom_ns_ref);
                namespaces.push(Namespace::Custom);
            }
            root.children().item(document);

            if !struct_parents.is_empty() {
                let mut parent_tree = root.parent_tree();
                let mut numbers = parent_tree.nums();
                for (index, parent) in struct_parents.iter().enumerate() {
                    let value = match *parent {
                        StructParent::Page { index: page, mcids } => {
                            let list = self.new_ref();
                            let mut refs = Vec::with_capacity(mcids as usize);
                            for mcid in 0..mcids {
                                refs.push(state.parents.page(page, mcid).ok_or(Error::Usage(
                                    "an identifier does not appear in the tag tree",
                                ))?);
                            }
                            parent_lists.push((list, refs));
                            list
                        }
                        StructParent::XObject { tag, mcids } => {
                            let list = self.new_ref();
                            let mut refs = Vec::with_capacity(mcids as usize);
                            for mcid in 0..mcids {
                                refs.push(state.parents.xobject(tag, mcid).ok_or(Error::Usage(
                                    "an identifier does not appear in the tag tree",
                                ))?);
                            }
                            parent_lists.push((list, refs));
                            list
                        }
                        // An annotation points at its parent element directly (ISO 32000-1,
                        // 14.7.5.4).
                        StructParent::Annotation { page, index } => self
                            .page_infos
                            .get(page)
                            .and_then(|page| page.annotations.get(index))
                            .and_then(|annotation| annotation.parent)
                            .ok_or(Error::Usage(
                                "an annotation identifier does not appear in the tag tree",
                            ))?,
                    };
                    numbers.insert(i32::try_from(index).unwrap_or(i32::MAX), value);
                }
                numbers.finish();
                parent_tree.finish();
            }

            if !state.id_tree.is_empty() {
                let mut id_tree = root.id_tree();
                let mut names = id_tree.names();
                for (name, reference) in &state.id_tree {
                    names.insert(Str(name.as_bytes()), *reference);
                }
            }
            if !struct_parents.is_empty() {
                root.parent_tree_next_key(i32::try_from(struct_parents.len()).unwrap_or(i32::MAX));
            }
            root.finish();
        }

        for namespace in namespaces {
            match namespace {
                Namespace::Standard => {
                    chunk.namespace(self.ssn_ref).pdf_2_ns();
                }
                Namespace::Custom => {
                    let mut ns = chunk.namespace(self.custom_ns_ref);
                    ns.ns(TextStr("https://github.com/RentnerKev/RentnerPDF"));
                    // Custom structure elements.
                    ns.role_map_ns()
                        .to_pdf_2_0(Name(b"Datetime"), StructRole2::Span, self.ssn_ref)
                        .to_pdf_2_0(Name(b"Terms"), StructRole2::Part, self.ssn_ref);
                    ns.finish();
                }
            }
        }
        for (list, refs) in parent_lists {
            let mut array = chunk.indirect(list).array();
            for reference in refs {
                array.item(reference);
            }
            array.finish();
        }

        self.chunk(Section::StructElements).extend(&state.elements);
        self.chunk(Section::StructTreeRoot).extend(&chunk);
        self.struct_tree_root = Some(struct_tree_ref);
        Ok(())
    }
}

/// The namespace objects that are written after the structure tree root.
enum Namespace {
    Standard,
    Custom,
}

#[cfg(test)]
mod tests;
