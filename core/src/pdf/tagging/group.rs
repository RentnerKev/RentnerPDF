//! The groups of the structure tree and how they are written.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::num::NonZeroU32;

use super::identifier::{Identifier, IdentifierInner, IdentifierType};
use super::tag::*;
use crate::geometry::matrix::Bounds;
use crate::pdf::configure::{PdfVersion, ValidationError, VersionedFeature};
use crate::pdf::error::{Error, Result};
use crate::pdf::page::page_root_transform;
use crate::pdf::serialize::Serializer;
use crate::pdf::writer::integer::IntegerBuffer;
use crate::pdf::writer::writers::StructElement;
use crate::pdf::writer::{Chunk, Finish, Ref, Str, TextStr};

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
pub(super) enum Child {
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
    pub(super) fn insert(slots: &mut Vec<Option<Ref>>, mcid: u32, parent: Ref) -> bool {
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
    pub(super) id_tree: BTreeMap<TagId, Ref>,
    /// The next number of a note, which gets an id automatically.
    pub(super) note_id: u32,
    pub(super) elements: Chunk,
}

impl TagGroup {
    pub(super) fn serialize(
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

    pub(super) fn validate(&self, id_tree: &BTreeMap<TagId, Ref>) -> Result<()> {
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
pub(super) fn write_children(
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
