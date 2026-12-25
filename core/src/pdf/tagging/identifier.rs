//! What connects marked content and annotations with the structure tree.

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
