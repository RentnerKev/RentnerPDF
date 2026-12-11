//! Files embedded in the PDF (Phase 5): their fields are checked while
//! decoding, their bytes come from the asset buffers (D-06), and the PDF output
//! writes them as embedded files with their relationship to the document.

use std::collections::HashSet;
use std::sync::Arc;

use rentnerpdf_pdf::Location;
use rentnerpdf_pdf::embed::{AssociationKind, EmbeddedFile, MimeType};

use crate::error::{Error, invalid};
use crate::ir::{Attachment, Relationship};

/// The longest attachment name; PDF names of files stay short in practice.
const MAX_NAME_BYTES: usize = 255;

/// Whether a viewer could save an attachment under `name` without being
/// steered elsewhere: a single path component (no `/`, `\` or the drive
/// separator `:`, not `.` or `..`), no control characters (which XMP
/// cannot hold either) and no bidirectional controls that disguise the
/// extension (`invoice\u{202E}lmx.exe`).
fn is_safe_file_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= MAX_NAME_BYTES
        && name != "."
        && name != ".."
        && !name.chars().any(|character| {
            matches!(character, '/' | '\\' | ':')
                || character.is_control()
                || is_bidi_control(character)
        })
}

/// Unicode's `Bidi_Control` set: the marks ALM, LRM and RLM besides the
/// embeddings, overrides and isolates. The marks are format characters
/// (`Cf`), so [`char::is_control`] does not see them.
fn is_bidi_control(character: char) -> bool {
    matches!(
        character,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// Checks the attachments' names, MIME types and dates; their assets are
/// checked with the other asset references.
///
/// # Errors
///
/// [`ErrorCode::InvalidDocument`](crate::ErrorCode::InvalidDocument) at the
/// offending field.
pub(crate) fn validate(attachments: &[Attachment]) -> Result<(), Error> {
    let mut names = HashSet::with_capacity(attachments.len());
    for (index, attachment) in attachments.iter().enumerate() {
        let path = format!("attachments[{index}]");
        let name = &attachment.name;
        if !is_safe_file_name(name) {
            return Err(invalid(
                format!(
                    "an attachment needs a file name of 1 to {MAX_NAME_BYTES} bytes without slashes, colons or control characters, for example factur-x.xml"
                ),
                format!("{path}.name"),
            ));
        }
        if attachment
            .description
            .as_deref()
            .is_some_and(|description| {
                description
                    .chars()
                    .any(crate::metadata::is_forbidden_in_xml)
            })
        {
            return Err(invalid(
                "an attachment description cannot contain control characters",
                format!("{path}.description"),
            ));
        }
        if !names.insert(name.as_str()) {
            return Err(invalid(
                format!("another attachment is already named \"{name}\""),
                format!("{path}.name"),
            ));
        }
        if let Some(mime_type) = &attachment.mime_type
            && MimeType::new(mime_type).is_none()
        {
            return Err(invalid(
                format!("\"{mime_type}\" is not a MIME type like text/xml or application/pdf"),
                format!("{path}.mimeType"),
            ));
        }
        if let Some(date) = &attachment.modification_date {
            crate::metadata::check_date(
                date,
                "modificationDate",
                &format!("{path}.modificationDate"),
            )?;
        }
    }
    Ok(())
}

/// The PDF output's embedded file for a validated attachment; `date` stands in for
/// a missing modification date (the document's creation date in PDF/A-3).
/// The invoice XML of a Factur-X / ZUGFeRD document (`invoice`) is an
/// alternative representation of the document unless it names another
/// relationship; Factur-X does not allow `Unspecified`.
pub(crate) fn embedded_file(
    attachment: &Attachment,
    data: Arc<Vec<u8>>,
    date: Option<&str>,
    invoice: bool,
    location: Option<Location>,
) -> EmbeddedFile {
    let default = if invoice {
        Relationship::Alternative
    } else {
        Relationship::default()
    };
    let association_kind = match attachment.relationship.unwrap_or(default) {
        Relationship::Source => AssociationKind::Source,
        Relationship::Data => AssociationKind::Data,
        Relationship::Alternative => AssociationKind::Alternative,
        Relationship::Supplement => AssociationKind::Supplement,
        Relationship::Unspecified => AssociationKind::Unspecified,
    };
    EmbeddedFile {
        path: attachment.name.clone(),
        mime_type: attachment.mime_type.as_deref().and_then(MimeType::new),
        description: attachment.description.clone(),
        association_kind,
        data: data.into(),
        modification_date: attachment
            .modification_date
            .as_deref()
            .or(date)
            .and_then(crate::metadata::date),
        // The PDF output compresses unless that makes the file larger.
        compress: None,
        location,
    }
}
