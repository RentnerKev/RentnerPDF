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

mod content;
mod group;
mod identifier;
mod roles;
mod tag;

use std::collections::BTreeMap;

pub use content::{ActualText, Alt, Artifact, ArtifactType, ContentTag, Expanded, Lang, SpanTag};
use group::{Child, write_children};
pub use group::{Node, TagGroup};
pub(crate) use group::{ParentMap, StructureWriter};
pub use identifier::Identifier;
pub(crate) use identifier::{IdentifierInner, IdentifierType};
use roles::{IntoUnit, write_compat};
pub use tag::*;

use crate::pdf::configure::{PdfVersion, ValidationError};
use crate::pdf::error::{Error, Result};
use crate::pdf::serialize::{Section, Serializer};
use crate::pdf::writer::types::{StructRole, StructRole2};
use crate::pdf::writer::writers::StructElement;
use crate::pdf::writer::{Finish, Name, Ref, Str, TextStr};

impl<T> IntoUnit for T {
    fn into_unit(self) {}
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
