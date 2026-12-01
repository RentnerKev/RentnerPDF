//! Output standards (PDF/A and PDF/UA-1, Phase 5): what a selected
//! standard requires of the document before anything is laid out, krilla's
//! configuration, and krilla's validation errors as `STANDARD_VIOLATION`
//! with an IR path. PDF/UA-1's own requirements (title, language, alt
//! text, no letterheads) are checked with the tagging (`crate::tagging`).
//!
//! Decided per feature (05 – API, "Standards and attachments"):
//!
//! - A creation date is required: PDF/A records it in the XMP history, and
//!   the engine never reads the clock.
//! - Letterheads (embedded PDF pages) are refused: krilla cannot verify
//!   that another PDF's content conforms. Flattening them is a follow-up.
//! - PDF/A-2 allows only PDF/A files as attachments, which the engine
//!   cannot verify either, so it refuses every attachment; PDF/A-3 allows
//!   any file with a MIME type and a description.
//! - What krilla finds while writing (a character without a glyph, a font
//!   whose license forbids embedding, an SVG gradient that needs
//!   PostScript, strings beyond the PDF limits) fails the render too. The
//!   engine never writes a file that claims a conformance it lacks.

use krilla::configure::{Accessibility, Archival, ConfigurationBuilder, ValidationError};
use krilla::embed::EmbedError;
use krilla::surface::Location;

use crate::error::{Error, ErrorCode};
use crate::ir::{Document, Standard};

/// Checks what the document's standards require before it is rendered;
/// the attachments' own fields are checked before this.
///
/// # Errors
///
/// [`ErrorCode::InvalidDocument`] for two standards of one family, a
/// standard selected twice or a Factur-X descriptor without its attachment
/// or a PDF/A-3 standard, and
/// [`ErrorCode::StandardViolation`] for content the standard forbids.
pub(crate) fn validate(document: &Document) -> Result<(), Error> {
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
    if let Some(factur_x) = &document.factur_x {
        if !pdfa.is_some_and(|standard| standard.pdfa_part() == Some(3)) {
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                "a Factur-X / ZUGFeRD invoice needs the standard pdf-a-3b or pdf-a-3u",
            )
            .at("facturX"));
        }
        let name = factur_x.file_name();
        if !document
            .attachments
            .iter()
            .any(|attachment| attachment.name == name)
        {
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                format!(
                    "no attachment is named \"{name}\"; attach the invoice XML under the name of documentFileName"
                ),
            )
            .at("facturX.documentFileName"));
        }
    }
    let Some(standard) = pdfa else {
        return Ok(());
    };
    let name = standard.as_str();
    if document.meta.creation_date.is_none() {
        return Err(violation(
            format!(
                "{name} needs a creation date in the metadata; the engine never reads the clock, so set creationDate"
            ),
            "meta.creationDate",
        ));
    }
    for (index, page) in document.pages.iter().enumerate() {
        if let Some((path, _)) = page.letterheads(index).into_iter().next() {
            return Err(violation(
                format!(
                    "{name} does not allow letterheads: the engine cannot verify that the embedded PDF page conforms"
                ),
                path,
            ));
        }
    }
    if standard.pdfa_part() == Some(2) && !document.attachments.is_empty() {
        return Err(violation(
            format!(
                "{name} allows only PDF/A files as attachments, which the engine cannot verify; use pdf-a-3b for attachments"
            ),
            "attachments[0]",
        ));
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

fn violation(message: impl Into<String>, path: impl Into<String>) -> Error {
    Error::new(ErrorCode::StandardViolation, message).at(path)
}

/// krilla's serialize settings for the document's standards; the default
/// settings without one, so other documents keep their bytes.
pub(crate) fn settings(standards: &[Standard]) -> Result<krilla::SerializeSettings, Error> {
    let mut builder = ConfigurationBuilder::new();
    for standard in standards {
        builder = match standard {
            Standard::PdfA2b => builder.with_archival_validator(Archival::A2_B),
            Standard::PdfA2u => builder.with_archival_validator(Archival::A2_U),
            Standard::PdfA3b => builder.with_archival_validator(Archival::A3_B),
            Standard::PdfA3u => builder.with_archival_validator(Archival::A3_U),
            Standard::PdfUa1 => builder.with_accessibility_validator(Accessibility::UA1),
        };
    }
    let configuration = builder.finish().map_err(|error| {
        Error::new(
            ErrorCode::Internal,
            format!("the standards cannot be combined: {error:?}"),
        )
    })?;
    Ok(krilla::SerializeSettings {
        configuration,
        ..krilla::SerializeSettings::default()
    })
}

/// krilla's first validation error as a `STANDARD_VIOLATION`; `at` maps a
/// krilla location to the IR path it was set for.
pub(crate) fn violation_error<'a>(
    errors: &[ValidationError],
    at: impl Fn(&Option<Location>) -> Option<&'a str>,
) -> Error {
    let Some(error) = errors.first() else {
        return Error::new(
            ErrorCode::Internal,
            "krilla reported a validation failure without an error",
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
            "the standard does not allow transparency".to_owned(),
            *location,
        ),
        ValidationError::ImageInterpolation(location) => (
            "the standard does not allow interpolated images".to_owned(),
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
