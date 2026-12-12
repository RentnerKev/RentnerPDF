//! Embedded files: attachments of the document, and the associated files of PDF/A-3 and
//! PDF 2.0.

use crate::data::Data;
pub use crate::pdf::configure::EmbedError;
use crate::pdf::configure::{PdfVersion, ValidationError};
use crate::pdf::metadata::{DateTime, pdf_date};
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::surface::Location;
use crate::pdf::writer::types::AssociationKind as PdfAssociationKind;
use crate::pdf::writer::{Finish, Name, Ref, Str, TextStr};

/// A file that is embedded in the document.
#[derive(Debug, Clone, Hash)]
pub struct EmbeddedFile {
    /// The path of the file, unique within the document.
    pub path: String,
    /// The MIME type of the file. PDF/A requires it.
    pub mime_type: Option<MimeType>,
    /// A description of the file. PDF/A requires it.
    pub description: Option<String>,
    /// How the file relates to the document.
    pub association_kind: AssociationKind,
    /// The content of the file.
    pub data: Data,
    /// The date the file was modified. PDF/A requires it.
    pub modification_date: Option<DateTime>,
    /// Whether to compress the file. `None` compresses it if that makes it clearly smaller.
    pub compress: Option<bool>,
    /// The location, which validation errors report.
    pub location: Option<Location>,
}

impl Cacheable for EmbeddedFile {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        ser.register_validation_error(ValidationError::EmbeddedFile(
            EmbedError::Existence,
            self.location,
        ));
        let stream_ref = ser.new_ref();
        let mut stream_chunk = ser.new_chunk();
        let version = ser.settings.pdf_version();

        let bytes = self.data.as_ref();
        let file_stream = match self.compress {
            Some(true) => ser.filter_stream_binary(bytes),
            Some(false) => ser.filter_stream_uncompressed(bytes),
            None => ser.filter_stream_auto(bytes),
        };
        let mut stream = stream_chunk.embedded_file(stream_ref, file_stream.data());
        file_stream.write_filters(&mut stream);
        if let Some(mime_type) = &self.mime_type {
            stream.subtype(Name(mime_type.0.as_bytes()));
        } else {
            ser.register_validation_error(ValidationError::EmbeddedFile(
                EmbedError::MissingMimeType,
                self.location,
            ));
        }
        let mut params = stream.params();
        params.size(i32::try_from(bytes.len()).unwrap_or(i32::MAX));
        if let Some(date_time) = self.modification_date {
            params.modification_date(pdf_date(date_time));
        } else {
            ser.register_validation_error(ValidationError::EmbeddedFile(
                EmbedError::MissingDate,
                self.location,
            ));
        }
        params.finish();
        stream.finish();

        let mut chunk = ser.new_chunk();
        let mut file_spec = chunk.file_spec(root);
        file_spec.path(Str(self.path.as_bytes()));
        if version >= PdfVersion::Pdf17 {
            file_spec.unic_file(TextStr(&self.path));
        }
        let mut files = file_spec.insert(Name(b"EF")).dict();
        files.pair(Name(b"F"), stream_ref);
        if version >= PdfVersion::Pdf17 {
            files.pair(Name(b"UF"), stream_ref);
        }
        files.finish();
        if ser.settings.supports_associated_files() {
            file_spec.association_kind(self.association_kind.to_pdf(version));
        }
        if let Some(description) = &self.description {
            file_spec.description(TextStr(description));
        } else {
            ser.register_validation_error(ValidationError::EmbeddedFile(
                EmbedError::MissingDescription,
                self.location,
            ));
        }
        file_spec.finish();
        ser.chunk(Section::EmbeddedFiles).extend(&chunk);
        ser.chunk(Section::EmbeddedFileStreams)
            .extend(&stream_chunk);
    }
}

/// How an embedded file relates to the document (`/AFRelationship`).
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum AssociationKind {
    /// The file is the source of the document.
    Source,
    /// The file holds data that the document presents, for example the invoice data of
    /// Factur-X.
    Data,
    /// The file is an alternative representation of the document.
    Alternative,
    /// The file supplements the document.
    Supplement,
    /// The file is a schema, for example the RELAX NG schema of the XMP metadata. Older
    /// versions than PDF 2.0 write it as unspecified.
    Schema,
    /// The relation is unknown.
    Unspecified,
}

impl AssociationKind {
    fn to_pdf(self, version: PdfVersion) -> PdfAssociationKind {
        match self {
            Self::Schema if version < PdfVersion::Pdf20 => PdfAssociationKind::Unspecified,
            Self::Schema => PdfAssociationKind::Schema,
            Self::Source => PdfAssociationKind::Source,
            Self::Data => PdfAssociationKind::Data,
            Self::Alternative => PdfAssociationKind::Alternative,
            Self::Supplement => PdfAssociationKind::Supplement,
            Self::Unspecified => PdfAssociationKind::Unspecified,
        }
    }
}

/// A MIME type, such as `application/pdf`.
#[derive(Debug, Clone, Hash)]
pub struct MimeType(String);

impl MimeType {
    /// The type, or `None` if it is not of the form `type/subtype`.
    pub fn new(mime_type: &str) -> Option<Self> {
        valid_mime_type(mime_type).then(|| Self(mime_type.to_string()))
    }
}

fn valid_mime_type(mime_type: &str) -> bool {
    let mut parts = mime_type.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(kind), Some(subtype), None) => valid_mime_part(kind) && valid_mime_part(subtype),
        _ => false,
    }
}

fn valid_mime_part(part: &str) -> bool {
    !part.is_empty()
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.'))
}

impl Serializer {
    /// Embeds a file; `None` if a file with the same path exists.
    pub(crate) fn embed_file(&mut self, file: EmbeddedFile) -> Option<()> {
        let name = file.path.clone();
        let reference = self.register(file);
        self.embedded_files
            .insert(name, reference)
            .is_none()
            .then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_types() {
        for valid in [
            "text/plain",
            "application/pdf",
            "application/octet-stream",
            "image/svg+xml",
        ] {
            assert!(valid_mime_type(valid), "{valid}");
        }
        for invalid in [
            "",
            "text",
            "text/",
            "/plain",
            "a/b/c",
            "text/pl ain",
            "te\u{e4}/x",
        ] {
            assert!(!valid_mime_type(invalid), "{invalid}");
        }
    }
}
