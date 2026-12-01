//! Files embedded in the PDF (Phase 5): their fields are checked while
//! decoding, their bytes come from the asset buffers (D-06), and krilla
//! writes them as embedded files with their relationship to the document.

use std::collections::HashSet;
use std::sync::Arc;

use krilla::embed::{AssociationKind, EmbeddedFile, MimeType};
use krilla::surface::Location;

use crate::error::{Error, ErrorCode};
use crate::ir::{Attachment, Relationship};

/// The longest attachment name; PDF names of files stay short in practice.
const MAX_NAME_BYTES: usize = 255;

/// Checks the attachments' names, MIME types and dates; their assets are
/// checked with the other asset references.
///
/// # Errors
///
/// [`ErrorCode::InvalidDocument`] at the offending field.
pub(crate) fn validate(attachments: &[Attachment]) -> Result<(), Error> {
    let mut names = HashSet::with_capacity(attachments.len());
    for (index, attachment) in attachments.iter().enumerate() {
        let path = format!("attachments[{index}]");
        let name = &attachment.name;
        if name.trim().is_empty() || name.len() > MAX_NAME_BYTES || name.contains(['/', '\\']) {
            return Err(invalid(
                format!(
                    "an attachment needs a file name of 1 to {MAX_NAME_BYTES} bytes without slashes, for example factur-x.xml"
                ),
                format!("{path}.name"),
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

fn invalid(message: impl Into<String>, path: String) -> Error {
    Error::new(ErrorCode::InvalidDocument, message).at(path)
}

/// krilla's embedded file for a validated attachment; `date` stands in for
/// a missing modification date (the document's creation date in PDF/A-3).
pub(crate) fn embedded_file(
    attachment: &Attachment,
    data: Arc<Vec<u8>>,
    date: Option<&str>,
    location: Option<Location>,
) -> EmbeddedFile {
    let association_kind = match attachment.relationship.unwrap_or_default() {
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
        // krilla compresses unless that makes the file larger.
        compress: None,
        location,
    }
}
