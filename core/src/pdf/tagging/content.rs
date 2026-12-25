//! The tags of page content: artifacts and spans.

use crate::geometry::Rect;
use crate::geometry::matrix::Bounds;
use crate::pdf::configure::PdfVersion;
use crate::pdf::page::page_root_transform;
use crate::pdf::writer::writers::PropertyList;
use crate::pdf::writer::{Name, TextStr};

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
