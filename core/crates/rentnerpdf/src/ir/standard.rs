//! Output standards and files embedded in the document (Phase 5): PDF/A
//! conformance levels and PDF/UA-1, attachments with their relationship to the
//! document, and the Factur-X / ZUGFeRD descriptor in the XMP metadata.

use crate::decode::wire::{wire_keyword, wire_struct};

/// A standard the PDF conforms to. The PDF output validates the document
/// while writing it; content the standard forbids fails the render with
/// `STANDARD_VIOLATION` instead of producing an invalid file.
///
/// PDF/A writes an output intent with an embedded sRGB ICC profile and
/// the conformance level in the XMP metadata. Levels `b` (basic) keep the
/// visual appearance; levels `u` also require every glyph to map to
/// Unicode, so text can be searched and copied; levels `a` (accessible)
/// also write a tagged PDF and need `meta.lang` and alt text, like
/// PDF/UA-1. PDF/A-1 (PDF 1.4) forbids transparency and attachments;
/// PDF/A-2 allows only PDF/A files as attachments, which the engine cannot
/// verify, so it refuses them; PDF/A-3 allows any file. PDF/A-4 (PDF 2.0)
/// requires Unicode text; `pdf-a-4f` and `pdf-a-4e` allow attachments,
/// `pdf-a-4` does not. PDF/A-4 cannot be combined with PDF/UA-1, which
/// needs PDF 1.7 or earlier.
///
/// Letterheads are drawn again with the engine's own drawing operations,
/// so the standard applies to them too; their text becomes shapes, and
/// their fonts must be embedded.
///
/// PDF/UA-1 (ISO 14289-1) writes a tagged PDF (see `tagged`) whose title
/// viewers show in their title bar, with the PDF/UA identification in the
/// XMP metadata. It needs `meta.title`, `meta.lang` and alt text for every
/// image, SVG and figure that is not decorative.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Standard {
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-1a"))]
    PdfA1a,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-1b"))]
    PdfA1b,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-2a"))]
    PdfA2a,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-2b"))]
    PdfA2b,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-2u"))]
    PdfA2u,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-3a"))]
    PdfA3a,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-3b"))]
    PdfA3b,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-3u"))]
    PdfA3u,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-4"))]
    PdfA4,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-4f"))]
    PdfA4f,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-a-4e"))]
    PdfA4e,
    #[cfg_attr(feature = "typescript", ts(rename = "pdf-ua-1"))]
    PdfUa1,
}

wire_keyword!(Standard {
    "pdf-a-1a" => PdfA1a,
    "pdf-a-1b" => PdfA1b,
    "pdf-a-2a" => PdfA2a,
    "pdf-a-2b" => PdfA2b,
    "pdf-a-2u" => PdfA2u,
    "pdf-a-3a" => PdfA3a,
    "pdf-a-3b" => PdfA3b,
    "pdf-a-3u" => PdfA3u,
    "pdf-a-4" => PdfA4,
    "pdf-a-4f" => PdfA4f,
    "pdf-a-4e" => PdfA4e,
    "pdf-ua-1" => PdfUa1,
});

impl Standard {
    /// The name in the IR and in messages, for example `pdf-a-3b`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PdfA1a => "pdf-a-1a",
            Self::PdfA1b => "pdf-a-1b",
            Self::PdfA2a => "pdf-a-2a",
            Self::PdfA2b => "pdf-a-2b",
            Self::PdfA2u => "pdf-a-2u",
            Self::PdfA3a => "pdf-a-3a",
            Self::PdfA3b => "pdf-a-3b",
            Self::PdfA3u => "pdf-a-3u",
            Self::PdfA4 => "pdf-a-4",
            Self::PdfA4f => "pdf-a-4f",
            Self::PdfA4e => "pdf-a-4e",
            Self::PdfUa1 => "pdf-ua-1",
        }
    }

    /// The PDF/A part (1 to 4), for standards of the PDF/A family.
    #[must_use]
    pub fn pdfa_part(self) -> Option<u8> {
        match self {
            Self::PdfA1a | Self::PdfA1b => Some(1),
            Self::PdfA2a | Self::PdfA2b | Self::PdfA2u => Some(2),
            Self::PdfA3a | Self::PdfA3b | Self::PdfA3u => Some(3),
            Self::PdfA4 | Self::PdfA4f | Self::PdfA4e => Some(4),
            Self::PdfUa1 => None,
        }
    }

    /// Whether the standard requires a tagged PDF with a language and alt
    /// text: the accessible PDF/A levels and PDF/UA-1.
    #[must_use]
    pub fn requires_tagging(self) -> bool {
        matches!(
            self,
            Self::PdfA1a | Self::PdfA2a | Self::PdfA3a | Self::PdfUa1
        )
    }

    /// Whether the standard allows attachments the engine can write:
    /// PDF/A-3, PDF/A-4f and PDF/A-4e allow any file; PDF/UA-1 does not
    /// restrict them.
    #[must_use]
    pub fn allows_attachments(self) -> bool {
        matches!(
            self,
            Self::PdfA3a | Self::PdfA3b | Self::PdfA3u | Self::PdfA4f | Self::PdfA4e | Self::PdfUa1
        )
    }
}

/// A file embedded in the PDF, listed in the viewer's attachments panel:
/// for example the XML of an electronic invoice (ZUGFeRD, Factur-X), the
/// data a chart was drawn from, or the source spreadsheet.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct Attachment {
    /// Index of the file's bytes in the asset buffers passed next to the
    /// JSON (D-06); an attachment needs a buffer no node uses.
    pub asset: u32,
    /// The file name viewers show and save the file as, for example
    /// `factur-x.xml`; unique in the document.
    pub name: String,
    /// MIME type, for example `text/xml` or `application/pdf`. Required by
    /// PDF/A-3 and PDF/A-4.
    #[cfg_attr(feature = "typescript", ts(as = "_", rename = "mimeType"))]
    pub mime_type: Option<String>,
    /// A description viewers show next to the file. Required by PDF/A-3 and
    /// PDF/A-4.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub description: Option<String>,
    /// How the file relates to the document (`/AFRelationship`); default
    /// `Unspecified`. Written in PDF/A-3 and PDF/A-4 (PDF 2.0), whose
    /// associated files carry it; other PDFs (PDF 1.7) have no associated
    /// files.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub relationship: Option<Relationship>,
    /// The file's modification date, in the format of `meta.creationDate`.
    /// The engine never reads the clock: without it the file has no date,
    /// except in PDF/A-3 and PDF/A-4, which get the document's
    /// `creationDate`.
    #[cfg_attr(feature = "typescript", ts(as = "_", rename = "modificationDate"))]
    pub modification_date: Option<String>,
}

wire_struct!(Attachment {
    asset: "asset" => required,
    name: "name" => required,
    mime_type: "mimeType" => optional,
    description: "description" => optional,
    relationship: "relationship" => optional,
    modification_date: "modificationDate" => optional,
});

/// How an attachment relates to the document (ISO 32000-2, 14.13).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Relationship {
    /// The document was created from this file.
    Source,
    /// The file holds the data the document presents, for example a
    /// table's values.
    Data,
    /// The file is an alternative representation of the document, for
    /// example the XML of an EN 16931 invoice.
    Alternative,
    /// The file supplements the document.
    Supplement,
    /// The relationship is not known or none of the above.
    #[default]
    Unspecified,
}

wire_keyword!(Relationship {
    "Source" => Source,
    "Data" => Data,
    "Alternative" => Alternative,
    "Supplement" => Supplement,
    "Unspecified" => Unspecified,
});

/// The Factur-X / ZUGFeRD (2.1 and later) descriptor written to the XMP
/// metadata, with its PDF/A extension schema: `fx:DocumentType` `INVOICE`,
/// `fx:DocumentFileName`, `fx:Version` `1.0` and `fx:ConformanceLevel`.
/// It needs a PDF/A-3 standard and an attachment named
/// `documentFileName`; the invoice XML itself comes from the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct FacturX {
    /// The profile of the invoice XML.
    #[cfg_attr(feature = "typescript", ts(rename = "conformanceLevel"))]
    pub conformance_level: FacturXLevel,
    /// The attachment that holds the invoice XML; default `factur-x.xml`
    /// (XRechnung in ZUGFeRD uses `xrechnung.xml`).
    #[cfg_attr(feature = "typescript", ts(as = "_", rename = "documentFileName"))]
    pub document_file_name: Option<String>,
}

wire_struct!(FacturX {
    conformance_level: "conformanceLevel" => required,
    document_file_name: "documentFileName" => optional,
});

impl FacturX {
    /// The default name of the invoice attachment.
    pub const DEFAULT_FILE_NAME: &'static str = "factur-x.xml";

    /// The name of the attachment that holds the invoice XML.
    #[must_use]
    pub fn file_name(&self) -> &str {
        self.document_file_name
            .as_deref()
            .unwrap_or(Self::DEFAULT_FILE_NAME)
    }
}

/// A Factur-X / ZUGFeRD profile, as written to `fx:ConformanceLevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum FacturXLevel {
    #[cfg_attr(feature = "typescript", ts(rename = "MINIMUM"))]
    Minimum,
    #[cfg_attr(feature = "typescript", ts(rename = "BASIC WL"))]
    BasicWl,
    #[cfg_attr(feature = "typescript", ts(rename = "BASIC"))]
    Basic,
    #[cfg_attr(feature = "typescript", ts(rename = "EN 16931"))]
    En16931,
    #[cfg_attr(feature = "typescript", ts(rename = "EXTENDED"))]
    Extended,
    #[cfg_attr(feature = "typescript", ts(rename = "XRECHNUNG"))]
    XRechnung,
}

wire_keyword!(FacturXLevel {
    "MINIMUM" => Minimum,
    "BASIC WL" => BasicWl,
    "BASIC" => Basic,
    "EN 16931" => En16931,
    "EXTENDED" => Extended,
    "XRECHNUNG" => XRechnung,
});

impl FacturXLevel {
    /// The value of `fx:ConformanceLevel`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Minimum => "MINIMUM",
            Self::BasicWl => "BASIC WL",
            Self::Basic => "BASIC",
            Self::En16931 => "EN 16931",
            Self::Extended => "EXTENDED",
            Self::XRechnung => "XRECHNUNG",
        }
    }
}
