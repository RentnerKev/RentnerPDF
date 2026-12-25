//! The names of the structure types in the versions of PDF.

use super::tag::*;
use crate::pdf::configure::PdfVersion;
use crate::pdf::serialize::Serializer;
use crate::pdf::writer::Name;
use crate::pdf::writer::types::{StructRole, StructRole2};
use crate::pdf::writer::writers::StructElement;

impl TagKind {
    /// Writes the role of the structure element.
    pub(super) fn write_kind(&self, element: &mut StructElement<'_>, ser: &mut Serializer) {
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

    pub(super) fn should_have_alt(&self) -> bool {
        matches!(self, Self::Figure(_) | Self::Formula(_))
    }

    pub(super) fn can_have_title(&self) -> bool {
        matches!(self, Self::Hn(_))
    }
}

/// The result of the setters of the struct element writer, dropped.
pub(super) trait IntoUnit {
    fn into_unit(self);
}

/// A PDF 2.0 document gets the PDF 2.0 role in the standard namespace; older ones get a
/// compatible PDF 1.7 role.
pub(super) fn write_compat(ser: &Serializer, element: &mut StructElement<'_>, role: StructRole2) {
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
