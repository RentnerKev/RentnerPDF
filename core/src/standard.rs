//! Output standards (PDF/A-1 to PDF/A-4 and PDF/UA-1, Phase 5): what a
//! selected standard requires of the document before anything is laid out,
//! the PDF output's configuration, and its validation errors as
//! `STANDARD_VIOLATION` with an IR path. The requirements of PDF/UA-1 and
//! the accessible PDF/A levels (title, language, alt text) are checked with
//! the tagging (`crate::tagging`).
//!
//! Decided per feature (05 – API, "Standards and attachments"):
//!
//! - A creation date is required: PDF/A records it in the XMP history, and
//!   the engine never reads the clock.
//! - Letterheads are drawn again with the output's drawing API instead of
//!   embedded (`crate::output::letterhead`): the output cannot verify another
//!   PDF's content, but validates the redrawn page like the rest. Their
//!   text becomes shapes, so a letterhead whose fonts are not embedded is
//!   refused when it is loaded (`crate::assets::flatten`).
//! - PDF/A-1 and PDF/A-4 (without `f` or `e`) forbid attachments. PDF/A-2
//!   allows only PDF/A files as attachments, which the engine cannot verify
//!   either, so it refuses every attachment. PDF/A-3, PDF/A-4f and
//!   PDF/A-4e allow any file; the engine asks for a MIME type and a
//!   description of each, which PDF/A-3 requires.
//! - PDF/A-1 to PDF/A-3 need a description of every custom XMP property
//!   for the PDF/A extension schema.
//! - PDF/UA-1 needs PDF 1.7 features (table header scopes, header and
//!   footer artifacts), so it cannot be combined with PDF/A-1 (PDF 1.4) or
//!   PDF/A-4 (PDF 2.0).
//! - What the PDF output finds while writing (a character without a glyph, a font
//!   whose license forbids embedding, an SVG gradient that needs
//!   PostScript, strings beyond the PDF limits) fails the render too. The
//!   engine never writes a file that claims a conformance it lacks.

use crate::pdf::Location;
use crate::pdf::configure::{Accessibility, Archival, ConfigurationBuilder, ValidationError};
use crate::pdf::embed::EmbedError;

use crate::error::{Error, ErrorCode};
use crate::ir::{Attachment, Document, Relationship, Standard};

/// Checks what the document's standards require before it is rendered;
/// the attachments' own fields are checked before this.
///
/// # Errors
///
/// [`ErrorCode::InvalidDocument`] for two standards of one family, a
/// standard selected twice, PDF/UA-1 with PDF/A-1 or PDF/A-4, or a
/// Factur-X descriptor without its attachment or a PDF/A-3 standard or
/// whose attachment has a relationship or MIME type Factur-X forbids, and
/// [`ErrorCode::StandardViolation`] for content the standard forbids.
pub(crate) fn validate(document: &Document) -> Result<(), Error> {
    if let Some(standard) = document.standards.first()
        && let Some(path) = crate::forms::first_field(document)
    {
        return Err(violation(
            format!(
                "interactive form fields are not supported with {}",
                standard.as_str()
            ),
            path,
        ));
    }
    let mut pdfa: Option<Standard> = None;
    for (index, standard) in document.standards.iter().enumerate() {
        if standard.pdfa_part().is_none()
            && document
                .standards
                .iter()
                .take(index)
                .any(|other| other == standard)
        {
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                format!("{} is selected twice", standard.as_str()),
            )
            .at(format!("standards[{index}]")));
        }
        if standard.pdfa_part().is_some() {
            if let Some(first) = pdfa {
                return Err(Error::new(
                    ErrorCode::InvalidDocument,
                    format!(
                        "a document conforms to one PDF/A level; it already selects {}",
                        first.as_str()
                    ),
                )
                .at(format!("standards[{index}]")));
            }
            pdfa = Some(*standard);
        }
    }
    if let Some(standard) = pdfa
        && matches!(standard.pdfa_part(), Some(1 | 4))
        && let Some(index) = document
            .standards
            .iter()
            .position(|standard| *standard == Standard::PdfUa1)
    {
        let version = if standard.pdfa_part() == Some(1) {
            "PDF 1.4"
        } else {
            "PDF 2.0"
        };
        return Err(Error::new(
            ErrorCode::InvalidDocument,
            format!(
                "pdf-ua-1 cannot be combined with {}, which writes {version}; pdf-ua-1 needs PDF 1.7, so combine it with a PDF/A-2 or PDF/A-3 level",
                standard.as_str()
            ),
        )
        .at(format!("standards[{index}]")));
    }
    if let Some(factur_x) = &document.factur_x {
        if !pdfa.is_some_and(|standard| standard.pdfa_part() == Some(3)) {
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                "a Factur-X / ZUGFeRD invoice needs a PDF/A-3 standard: pdf-a-3a, pdf-a-3b or pdf-a-3u",
            )
            .at("facturX"));
        }
        let name = factur_x.file_name();
        let Some((index, invoice)) = document
            .attachments
            .iter()
            .enumerate()
            .find(|(_, attachment)| attachment.name == name)
        else {
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                format!(
                    "no attachment is named \"{name}\"; attach the invoice XML under the name of documentFileName"
                ),
            )
            .at("facturX.documentFileName"));
        };
        check_invoice_attachment(invoice, index)?;
    }
    let Some(standard) = pdfa else {
        return Ok(());
    };
    let name = standard.as_str();
    if document
        .initial_view
        .as_ref()
        .is_some_and(|view| view.print == Some(true))
    {
        return Err(violation(
            format!("{name} does not allow a file to open the print dialog; leave out `print`"),
            "initialView.print",
        ));
    }
    if document.meta.creation_date.is_none() {
        return Err(violation(
            format!(
                "{name} needs a creation date in the metadata; the engine never reads the clock, so set creationDate"
            ),
            "meta.creationDate",
        ));
    }
    if !standard.allows_attachments() && !document.attachments.is_empty() {
        let message = match standard.pdfa_part() {
            Some(2) => format!(
                "{name} allows only PDF/A files as attachments, which the engine cannot verify; use pdf-a-3b for attachments"
            ),
            Some(4) => format!("{name} does not allow attachments; use pdf-a-4f for attachments"),
            _ => format!("{name} does not allow attachments; use pdf-a-3b for attachments"),
        };
        return Err(violation(message, "attachments[0]"));
    }
    if matches!(standard.pdfa_part(), Some(1..=3)) {
        for (index, schema) in document.meta.xmp.iter().enumerate() {
            if let Some(property) = schema
                .properties
                .iter()
                .position(|property| property.description.is_none())
            {
                return Err(violation(
                    format!(
                        "{name} needs a description of every custom XMP property, which it writes to the PDF/A extension schema"
                    ),
                    format!("meta.xmp[{index}].properties[{property}].description"),
                ));
            }
        }
    }
    for (index, attachment) in document.attachments.iter().enumerate() {
        let path = format!("attachments[{index}]");
        if attachment.mime_type.is_none() {
            return Err(violation(
                format!("{name} needs the MIME type of every attachment, for example text/xml"),
                format!("{path}.mimeType"),
            ));
        }
        if attachment.description.is_none() {
            return Err(violation(
                format!("{name} needs a description of every attachment"),
                format!("{path}.description"),
            ));
        }
    }
    Ok(())
}

/// Factur-X and ZUGFeRD allow only the relationships `Alternative`, `Data`
/// and `Source` for the invoice XML, which `embedded_file` writes as
/// `Alternative` when none is given, and an XML MIME type.
fn check_invoice_attachment(invoice: &Attachment, index: usize) -> Result<(), Error> {
    let path = format!("attachments[{index}]");
    if matches!(
        invoice.relationship,
        Some(Relationship::Supplement | Relationship::Unspecified)
    ) {
        return Err(Error::new(
            ErrorCode::InvalidDocument,
            "the Factur-X / ZUGFeRD invoice needs the relationship Alternative, Data or Source",
        )
        .at(format!("{path}.relationship")));
    }
    if let Some(mime_type) = invoice.mime_type.as_deref()
        && !["text/xml", "application/xml"]
            .iter()
            .any(|xml| mime_type.eq_ignore_ascii_case(xml))
    {
        return Err(Error::new(
            ErrorCode::InvalidDocument,
            format!(
                "the Factur-X / ZUGFeRD invoice is XML: its MIME type must be text/xml, not \"{mime_type}\""
            ),
        )
        .at(format!("{path}.mimeType")));
    }
    Ok(())
}

/// Checks that a file with a standard has no frames of `debugLayout`. The
/// preview of its document may have them.
///
/// # Errors
///
/// [`ErrorCode::StandardViolation`] if it would.
pub(crate) fn check_frames(document: &Document) -> Result<(), Error> {
    match document.standards.first() {
        Some(standard) if document.shows_layout() => Err(violation(
            format!(
                "`debugLayout` draws over the pages, which a file with {} must not have: leave one of them out",
                standard.as_str()
            ),
            "debugLayout",
        )),
        _ => Ok(()),
    }
}

fn violation(message: impl Into<String>, path: impl Into<String>) -> Error {
    Error::new(ErrorCode::StandardViolation, message).at(path)
}

/// The PDF output's serialize settings for the document's standards; the default
/// settings without one, so other documents keep their bytes.
pub(crate) fn settings(standards: &[Standard]) -> Result<crate::pdf::SerializeSettings, Error> {
    let mut builder = ConfigurationBuilder::new();
    for standard in standards {
        builder = match standard {
            Standard::PdfA1a => builder.with_archival_validator(Archival::A1_A),
            Standard::PdfA1b => builder.with_archival_validator(Archival::A1_B),
            Standard::PdfA2a => builder.with_archival_validator(Archival::A2_A),
            Standard::PdfA2b => builder.with_archival_validator(Archival::A2_B),
            Standard::PdfA2u => builder.with_archival_validator(Archival::A2_U),
            Standard::PdfA3a => builder.with_archival_validator(Archival::A3_A),
            Standard::PdfA3b => builder.with_archival_validator(Archival::A3_B),
            Standard::PdfA3u => builder.with_archival_validator(Archival::A3_U),
            Standard::PdfA4 => builder.with_archival_validator(Archival::A4),
            Standard::PdfA4f => builder.with_archival_validator(Archival::A4F),
            Standard::PdfA4e => builder.with_archival_validator(Archival::A4E),
            Standard::PdfUa1 => builder.with_accessibility_validator(Accessibility::UA1),
        };
    }
    // `validate` refuses the combinations the PDF output cannot configure.
    let configuration = builder.finish().map_err(|error| {
        Error::new(
            ErrorCode::Internal,
            format!("the standards cannot be combined: {error:?}"),
        )
    })?;
    Ok(crate::pdf::SerializeSettings {
        configuration,
        ..crate::pdf::SerializeSettings::default()
    })
}

/// The PDF output's first validation error as a `STANDARD_VIOLATION`; `at` maps a
/// output location to the IR path it was set for.
pub(crate) fn violation_error<'a>(
    error: Option<&ValidationError>,
    at: impl Fn(&Option<Location>) -> Option<&'a str>,
) -> Error {
    let Some(error) = error else {
        return Error::new(
            ErrorCode::Internal,
            "the PDF output reported a validation failure without an error",
        );
    };
    let (message, location) = match error {
        ValidationError::ContainsNotDefGlyph(_, location, text) => (
            format!(
                "the text \"{text}\" has a character that no registered font covers; the standard forbids the empty .notdef glyph, so register a font with this character"
            ),
            *location,
        ),
        ValidationError::NoCodepointMapping(_, glyph, location) => (
            format!(
                "glyph {} maps to no Unicode text; the -u levels need text for every glyph",
                glyph.to_u32()
            ),
            *location,
        ),
        ValidationError::InvalidCodepointMapping(_, _, character, location) => (
            format!(
                "the text contains U+{:04X}, which the standard does not allow as a glyph's text",
                u32::from(*character)
            ),
            *location,
        ),
        ValidationError::UnicodePrivateArea(_, _, character, location) => (
            format!(
                "the text contains U+{:04X} from the private use area, which the standard does not allow",
                u32::from(*character)
            ),
            *location,
        ),
        ValidationError::RestrictedLicense(_) => (
            "the license of a registered font does not allow embedding it, which the standard requires".to_owned(),
            None,
        ),
        ValidationError::ContainsPostScript(location) => (
            "an SVG uses a repeating or reflecting gradient or a sweep gradient, which needs PostScript functions the standard forbids".to_owned(),
            *location,
        ),
        ValidationError::Transparency(location) => (
            "PDF/A-1 does not allow transparency (opacity, soft masks, blend modes or images with an alpha channel); PDF/A-2 and later allow it".to_owned(),
            *location,
        ),
        ValidationError::EmbeddedPDF(location) => (
            "the standard does not allow embedded PDF pages".to_owned(),
            *location,
        ),
        ValidationError::EmbeddedFile(kind, location) => (
            match kind {
                EmbedError::Existence => "the standard does not allow attachments",
                EmbedError::MissingDate => "the standard needs a modification date of the attachment",
                EmbedError::MissingDescription => "the standard needs a description of the attachment",
                EmbedError::MissingMimeType => "the standard needs the MIME type of the attachment",
            }
            .to_owned(),
            *location,
        ),
        ValidationError::TooLongString => (
            "a text such as the title is longer than the 32,767 bytes the standard allows".to_owned(),
            None,
        ),
        ValidationError::TooLongName => (
            "a name such as a font name is longer than the 127 bytes the standard allows".to_owned(),
            None,
        ),
        ValidationError::TooHighQNestingLevel => (
            "graphics are nested deeper than the 28 levels the standard allows".to_owned(),
            None,
        ),
        ValidationError::TooLongArray => (
            "an array has more than the 8,191 entries PDF/A-1 allows, for example the structure tree of a long tagged document: use pdf-a-2a or later".to_owned(),
            None,
        ),
        ValidationError::TooLongDictionary => (
            "a dictionary has more than the 4,095 entries PDF/A-1 allows".to_owned(),
            None,
        ),
        ValidationError::TooLargeFloat => (
            "a coordinate or another number is larger than the 32,767 PDF/A-1 allows".to_owned(),
            None,
        ),
        ValidationError::TooManyIndirectObjects => (
            "the document has more than the 8,388,607 objects the standard allows".to_owned(),
            None,
        ),
        ValidationError::MissingDocumentDate => (
            "the standard needs a creation date in the metadata".to_owned(),
            None,
        ),
        ValidationError::NoDocumentTitle => (
            "the standard needs a document title (`title`)".to_owned(),
            None,
        ),
        ValidationError::NoDocumentLanguage => (
            "the standard needs the document language (`lang`)".to_owned(),
            None,
        ),
        ValidationError::MissingAltText(location) => (
            "a figure has no alt text".to_owned(),
            *location,
        ),
        ValidationError::OpensPrintDialog => (
            "the standard does not allow a file to open the print dialog".to_owned(),
            None,
        ),
        ValidationError::MissingHeadingTitle => (
            "a heading has no text".to_owned(),
            None,
        ),
        ValidationError::MissingAnnotationAltText(location) => (
            "a link has no description".to_owned(),
            *location,
        ),
        other => (format!("the standard does not allow {other:?}"), None),
    };
    let failure = Error::new(ErrorCode::StandardViolation, message);
    match at(&location) {
        Some(path) => failure.at(path),
        None if matches!(error, ValidationError::MissingDocumentDate) => {
            failure.at("meta.creationDate")
        }
        None => failure,
    }
}

#[cfg(test)]
mod tests;
