//! Exporting with a specific PDF conformance level.
//!
//! A validator restricts the features a document may use. The writer records a
//! [`ValidationError`] where the document uses something the selected validators prohibit,
//! together with the [`Location`] set on the surface at that time. `Document::finish` returns
//! the errors; `Document::finish_relaxed` returns them with the file and claims conformance
//! only to the validators that were not violated.
//!
//! A check is added by registering its error with `Serializer::register_validation_error`;
//! [`Validators::prohibits`] decides which errors count. The `pdfaid` and `pdfuaid` XMP
//! properties and the XMP extension schemas of each validator are written by
//! `Validators::write_xmp` and `Validators::extension_schemas`.
//! Separation colours are not supported yet, so [`ValidationError::InconsistentSeparationFallback`]
//! names the colorant by its string.

use std::borrow::Cow;

use crate::fonts::sfnt::GlyphId;
use crate::pdf::configure::PdfVersion;
use crate::pdf::metadata::write_extension_schemas;
use crate::pdf::metadata::writer::{Namespace as XmpNamespace, XmpWriter};
use crate::pdf::metadata::xmp::{Namespace, PropertyDescription, Schema, SimpleType};
use crate::pdf::surface::Location;
use crate::pdf::text::Font;
use crate::pdf::writer::types::OutputIntentSubtype;

/// Why an embedded file violates a standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmbedError {
    /// The standard forbids embedded files.
    Existence,
    /// The file has no modification date.
    MissingDate,
    /// The file has no description.
    MissingDescription,
    /// The file has no MIME type.
    MissingMimeType,
}

/// A violation of a standard.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ValidationError {
    /// A string is longer than 32767 bytes.
    TooLongString,
    /// A name is longer than 127 bytes.
    TooLongName,
    /// An array has more than 8191 elements.
    TooLongArray,
    /// A dictionary has more than 4095 entries.
    TooLongDictionary,
    /// A real number exceeds 32767.
    TooLargeFloat,
    /// The file has more than 8388607 indirect objects.
    TooManyIndirectObjects,
    /// Graphics states are nested deeper than 28 levels.
    TooHighQNestingLevel,
    /// A PostScript function is used.
    ContainsPostScript(Option<Location>),
    /// A CMYK colour is used without an ICC profile for CMYK.
    MissingCMYKProfile,
    /// A colorant has two different fallback colours.
    InconsistentSeparationFallback(String),
    /// Text uses the empty `.notdef` glyph.
    ContainsNotDefGlyph(Font, Option<Location>, String),
    /// A glyph has no Unicode mapping.
    NoCodepointMapping(Font, GlyphId, Option<Location>),
    /// A glyph maps to a code point the standard forbids.
    InvalidCodepointMapping(Font, GlyphId, char, Option<Location>),
    /// A glyph maps to a code point of the private use area.
    UnicodePrivateArea(Font, GlyphId, char, Option<Location>),
    /// The licence of a font forbids embedding it.
    RestrictedLicense(Font),
    /// The catalog has no `/Lang`.
    NoDocumentLanguage,
    /// The document has no title.
    NoDocumentTitle,
    /// A figure has no alternative text.
    MissingAltText(Option<Location>),
    /// A heading has no title.
    MissingHeadingTitle,
    /// The document has no outline.
    MissingDocumentOutline,
    /// An annotation has no alternative text.
    MissingAnnotationAltText(Option<Location>),
    /// A form field has no alternate name.
    MissingFieldAltName(Option<Location>),
    /// The document has no creation or modification date.
    MissingDocumentDate,
    /// Transparency is used.
    Transparency(Option<Location>),
    /// An image sets `/Interpolate`.
    ImageInterpolation(Option<Location>),
    /// An embedded file violates the standard.
    EmbeddedFile(EmbedError, Option<Location>),
    /// The document is not tagged.
    MissingTagging,
    /// An annotation has an appearance that depends on a condition.
    AnnotationHasConditionalAppearance(Option<Location>),
    /// An action changes the document.
    ContainsMutatingAction(Option<Location>),
    /// An object has additional actions.
    ContainsAdditionalActions(Option<Location>),
    /// A page of another PDF is embedded.
    EmbeddedPDF(Option<Location>),
    /// A feature needs a newer PDF version than the selected one.
    RequiresNewerPdfVersion(VersionedFeature, Option<Location>),
    /// A custom XMP property has no description for the extension schema.
    MissingXmpPropertyDescription {
        /// The namespace of the property.
        namespace_uri: String,
        /// The name of the property.
        property_name: String,
    },
    /// A custom XMP property has a value type the extension schema cannot describe.
    UnsupportedXmpValueType {
        /// The namespace of the property.
        namespace_uri: String,
        /// The name of the property.
        property_name: String,
    },
}

/// A feature that needs a minimum PDF version.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VersionedFeature {
    /// `/Tabs /S` on pages.
    StructureOrderTabbing,
    /// The `Header` and `Footer` artifact subtypes.
    HeaderFooterArtifactSubtypes,
    /// The `Scope` attribute of table headers.
    TableHeaderScope,
}

impl VersionedFeature {
    /// The oldest version that has the feature.
    pub fn minimum_pdf_version(&self) -> PdfVersion {
        match self {
            Self::StructureOrderTabbing | Self::TableHeaderScope => PdfVersion::Pdf15,
            Self::HeaderFooterArtifactSubtypes => PdfVersion::Pdf17,
        }
    }
}

/// The active validators: at most one archival and one accessibility standard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Validators {
    a: Option<Archival>,
    ua: Option<Accessibility>,
}

/// The errors of a document, each with the validators that prohibit it.
pub type ValidationReport = Vec<(ValidationError, Validators)>;

impl Validators {
    /// The validators that prohibit the error, if any does.
    pub fn prohibits(self, error: &ValidationError) -> Option<Self> {
        let a = self.a.filter(|v| v.prohibits(error));
        let ua = self.ua.filter(|v| v.prohibits(error));
        (a.is_some() || ua.is_some()).then_some(Self { a, ua })
    }

    /// Whether no validator is active.
    pub fn is_empty(self) -> bool {
        self.a.is_none() && self.ua.is_none()
    }

    /// The number of active validators.
    pub fn len(self) -> usize {
        usize::from(self.a.is_some()) + usize::from(self.ua.is_some())
    }

    /// The archival validator.
    pub fn archival(self) -> Option<Archival> {
        self.a
    }

    /// The accessibility validator.
    pub fn accessibility(self) -> Option<Accessibility> {
        self.ua
    }

    pub(crate) fn remove(&mut self, other: Self) {
        if other.a.is_some() {
            self.a = None;
        }
        if other.ua.is_some() {
            self.ua = None;
        }
    }

    pub(crate) fn requires_codepoint_mappings(self) -> bool {
        self.a.is_some_and(Archival::requires_codepoint_mappings) || self.ua.is_some()
    }

    pub(crate) fn requires_display_doc_title(self) -> bool {
        self.ua.is_some()
    }

    pub(crate) fn requires_no_device_cs(self) -> bool {
        self.a.is_some()
    }

    pub(crate) fn requires_tagging(self) -> bool {
        self.a.is_some_and(Archival::requires_tagging) || self.ua.is_some()
    }

    pub(crate) fn requires_xmp_metadata(self) -> bool {
        !self.is_empty()
    }

    pub(crate) fn requires_xmp_metadata_extension_schema(self) -> bool {
        self.a
            .is_some_and(Archival::requires_xmp_metadata_extension_schema)
    }

    pub(crate) fn uses_xmp_2005_predefined_schemas(self) -> bool {
        self.a
            .is_some_and(Archival::uses_xmp_2005_predefined_schemas)
    }

    pub(crate) fn prohibits_instance_id_in_xmp_metadata(self) -> bool {
        self.a.is_some_and(|a| a.is_part(1))
    }

    pub(crate) fn requires_file_provenance_information(self) -> bool {
        self.a.is_some()
    }

    pub(crate) fn prohibits_info_dict(self) -> bool {
        self.a.is_some_and(|a| a.is_part(4))
    }

    pub(crate) fn requires_binary_header(self) -> bool {
        self.a.is_some()
    }

    pub(crate) fn requires_embedded_files_when_empty(self) -> bool {
        self.a == Some(Archival::A4F)
    }

    pub(crate) fn specifies_associated_files(self) -> bool {
        self.a.is_some_and(|a| a.is_part(3))
    }

    pub(crate) fn output_intent(self) -> Option<OutputIntentSubtype> {
        self.a.map(|_| OutputIntentSubtype::PDFA)
    }

    pub(crate) fn recommends_xmp_relax_ng_schema(self) -> bool {
        matches!(self.a, Some(Archival::A4F | Archival::A4E))
    }

    /// The PDF/A extension schemas describing the properties the PDF writer writes
    /// itself.
    pub(crate) fn extension_schemas(self) -> Vec<Schema> {
        let mut schemas = Vec::new();
        if self.requires_xmp_metadata_extension_schema() {
            if let Some(a) = self.a {
                schemas.extend(a.extension_schemas());
            }
            if let Some(ua) = self.ua {
                schemas.extend(ua.extension_schemas());
            }
        }

        schemas
    }

    pub(crate) fn write_xmp(self, xmp: &mut XmpWriter, user_schemas: Vec<Cow<Schema>>) {
        if self.requires_xmp_metadata_extension_schema() {
            write_extension_schemas(xmp, self.extension_schemas(), user_schemas);
        }

        if let Some(a) = self.a {
            a.write_xmp(xmp);
        }

        if let Some(ua) = self.ua {
            ua.write_xmp(xmp);
        }
    }

    /// The newest PDF version all validators allow.
    pub fn max(self) -> PdfVersion {
        self.a
            .map_or(PdfVersion::MAX, Archival::max)
            .min(self.ua.map_or(PdfVersion::MAX, Accessibility::max))
    }

    /// The oldest PDF version all validators allow, if one of them requires one.
    pub fn min(self) -> Option<PdfVersion> {
        self.a
            .and_then(Archival::min)
            .max(self.ua.and_then(Accessibility::min))
    }
}

impl IntoIterator for Validators {
    type Item = Validator;
    type IntoIter = std::iter::Flatten<std::array::IntoIter<Option<Validator>, 2>>;

    fn into_iter(self) -> Self::IntoIter {
        [self.a.map(Validator::A), self.ua.map(Validator::Ua)]
            .into_iter()
            .flatten()
    }
}

/// Collects validators and checks that their version ranges overlap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Hash)]
pub struct ValidatorsBuilder(Validators);

impl ValidatorsBuilder {
    /// Sets a validator.
    pub fn set_validator(self, validator: Validator) -> Self {
        match validator {
            Validator::A(a) => self.with_archival_validator(a),
            Validator::Ua(ua) => self.with_accessibility_validator(ua),
        }
    }

    /// Sets the archival validator.
    pub fn with_archival_validator(mut self, archival: Archival) -> Self {
        self.0.a = Some(archival);
        self
    }

    /// Sets the accessibility validator.
    pub fn with_accessibility_validator(mut self, accessibility: Accessibility) -> Self {
        self.0.ua = Some(accessibility);
        self
    }

    pub(crate) fn finish(self) -> Result<Validators, Validators> {
        let min = self.0.min().unwrap_or(PdfVersion::MIN);
        if min > self.0.max() {
            Err(self.0)
        } else {
            Ok(self.0)
        }
    }
}

/// An archival or an accessibility validator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Validator {
    /// A PDF/A level.
    A(Archival),
    /// A PDF/UA level.
    Ua(Accessibility),
}

impl Validator {
    /// The oldest PDF version of the validator.
    pub fn min(self) -> Option<PdfVersion> {
        match self {
            Self::A(a) => a.min(),
            Self::Ua(ua) => ua.min(),
        }
    }

    /// The newest PDF version of the validator.
    pub fn max(self) -> PdfVersion {
        match self {
            Self::A(a) => a.max(),
            Self::Ua(ua) => ua.max(),
        }
    }

    /// The name of the standard, such as `PDF/A-2b`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::A(a) => a.as_str(),
            Self::Ua(ua) => ua.as_str(),
        }
    }
}

impl From<Archival> for Validator {
    fn from(a: Archival) -> Self {
        Self::A(a)
    }
}

impl From<Accessibility> for Validator {
    fn from(ua: Accessibility) -> Self {
        Self::Ua(ua)
    }
}

/// A PDF/A level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types, missing_docs)]
pub enum Archival {
    A1_A,
    A1_B,
    A2_A,
    A2_B,
    A2_U,
    A3_A,
    A3_B,
    A3_U,
    A4,
    A4F,
    A4E,
}

impl Archival {
    pub(crate) fn write_xmp(self, xmp: &mut XmpWriter) {
        match self {
            Self::A1_A => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(1);
                xmp.element("conformance", XmpNamespace::PDF_A_ID)
                    .value("A");
            }
            Self::A1_B => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(1);
                xmp.element("conformance", XmpNamespace::PDF_A_ID)
                    .value("B");
            }
            Self::A2_A => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(2);
                xmp.element("conformance", XmpNamespace::PDF_A_ID)
                    .value("A");
            }
            Self::A2_B => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(2);
                xmp.element("conformance", XmpNamespace::PDF_A_ID)
                    .value("B");
            }
            Self::A2_U => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(2);
                xmp.element("conformance", XmpNamespace::PDF_A_ID)
                    .value("U");
            }
            Self::A3_A => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(3);
                xmp.element("conformance", XmpNamespace::PDF_A_ID)
                    .value("A");
            }
            Self::A3_B => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(3);
                xmp.element("conformance", XmpNamespace::PDF_A_ID)
                    .value("B");
            }
            Self::A3_U => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(3);
                xmp.element("conformance", XmpNamespace::PDF_A_ID)
                    .value("U");
            }
            Self::A4 => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(4);
                xmp.element("rev", XmpNamespace::PDF_A_ID).value(2020);
            }
            Self::A4F => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(4);
                xmp.element("rev", XmpNamespace::PDF_A_ID).value(2020);
                xmp.element("conformance", XmpNamespace::PDF_A_ID)
                    .value("F");
            }
            Self::A4E => {
                xmp.element("part", XmpNamespace::PDF_A_ID).value(4);
                xmp.element("rev", XmpNamespace::PDF_A_ID).value(2020);
                xmp.element("conformance", XmpNamespace::PDF_A_ID)
                    .value("E");
            }
        }
    }

    pub(crate) fn extension_schemas(self) -> Vec<Schema> {
        if !self.requires_xmp_metadata_extension_schema() {
            return vec![];
        }

        vec![
            builtin_schema(XmpNamespace::XMP_MEDIA).property(
                PropertyDescription::new(
                    "InstanceID",
                    SimpleType::Text,
                    "UUID based identifier for specific incarnation of a document",
                )
                .internal(),
            ),
            builtin_schema(XmpNamespace::ADOBE_PDF)
                .property(PropertyDescription::new(
                    "Keywords",
                    SimpleType::Text,
                    "Keywords associated with the document",
                ))
                .property(
                    PropertyDescription::new(
                        "PDFVersion",
                        SimpleType::Text,
                        "Version of the PDF specification to which the document conforms",
                    )
                    .internal(),
                )
                .property(
                    PropertyDescription::new(
                        "Producer",
                        SimpleType::Text,
                        "Name of the application that created the PDF document",
                    )
                    .internal(),
                )
                .property(
                    PropertyDescription::new(
                        "Trapped",
                        SimpleType::Text,
                        "Whether the document has been trapped",
                    )
                    .internal(),
                ),
        ]
    }

    /// The part of ISO 19005.
    fn is_part(self, part: u8) -> bool {
        let own = match self {
            Self::A1_A | Self::A1_B => 1,
            Self::A2_A | Self::A2_B | Self::A2_U => 2,
            Self::A3_A | Self::A3_B | Self::A3_U => 3,
            Self::A4 | Self::A4F | Self::A4E => 4,
        };
        own == part
    }

    /// The conformance letter: `A` is accessible, `U` has Unicode text.
    fn accessible(self) -> bool {
        matches!(self, Self::A1_A | Self::A2_A | Self::A3_A)
    }

    fn unicode(self) -> bool {
        matches!(self, Self::A2_U | Self::A3_U)
    }

    fn prohibits(self, error: &ValidationError) -> bool {
        use ValidationError as E;
        // XMP properties need the extension schema of parts 1 to 3.
        if matches!(
            error,
            E::MissingXmpPropertyDescription { .. } | E::UnsupportedXmpValueType { .. }
        ) {
            return self.requires_xmp_metadata_extension_schema();
        }
        if self.is_part(1) {
            match error {
                E::TooLongString
                | E::TooLongName
                | E::TooLongArray
                | E::TooLongDictionary
                | E::TooLargeFloat
                | E::TooManyIndirectObjects
                | E::TooHighQNestingLevel
                | E::ContainsPostScript(_)
                | E::MissingCMYKProfile
                | E::RestrictedLicense(_)
                | E::MissingDocumentDate
                | E::Transparency(_)
                | E::ImageInterpolation(_)
                | E::EmbeddedFile(EmbedError::Existence, _)
                | E::AnnotationHasConditionalAppearance(_)
                | E::ContainsMutatingAction(_)
                | E::ContainsAdditionalActions(_)
                | E::EmbeddedPDF(_) => true,
                E::ContainsNotDefGlyph(..)
                | E::NoCodepointMapping(..)
                | E::NoDocumentLanguage
                | E::MissingAltText(_)
                | E::MissingAnnotationAltText(_)
                | E::MissingFieldAltName(_)
                | E::MissingTagging => self.accessible(),
                _ => false,
            }
        } else if self.is_part(2) || self.is_part(3) {
            let part_2 = self.is_part(2);
            match error {
                E::TooLongString
                | E::TooLongName
                | E::TooManyIndirectObjects
                | E::TooHighQNestingLevel
                | E::ContainsPostScript(_)
                | E::MissingCMYKProfile
                | E::InconsistentSeparationFallback(_)
                | E::ContainsNotDefGlyph(..)
                | E::RestrictedLicense(_)
                | E::MissingDocumentDate
                | E::ImageInterpolation(_)
                | E::AnnotationHasConditionalAppearance(_)
                | E::ContainsMutatingAction(_)
                | E::ContainsAdditionalActions(_)
                | E::EmbeddedPDF(_) => true,
                E::EmbeddedFile(EmbedError::Existence, _) => part_2,
                E::EmbeddedFile(..) => !part_2,
                E::UnicodePrivateArea(..)
                | E::NoDocumentLanguage
                | E::MissingAltText(_)
                | E::MissingAnnotationAltText(_)
                | E::MissingFieldAltName(_)
                | E::MissingTagging => self.accessible(),
                E::NoCodepointMapping(..) | E::InvalidCodepointMapping(..) => {
                    self.accessible() || self.unicode()
                }
                _ => false,
            }
        } else {
            match error {
                E::MissingCMYKProfile
                | E::InconsistentSeparationFallback(_)
                | E::ContainsNotDefGlyph(..)
                | E::NoCodepointMapping(..)
                | E::InvalidCodepointMapping(..)
                | E::UnicodePrivateArea(..)
                | E::RestrictedLicense(_)
                | E::MissingDocumentDate
                | E::ImageInterpolation(_)
                | E::AnnotationHasConditionalAppearance(_)
                | E::ContainsMutatingAction(_)
                | E::EmbeddedPDF(_) => true,
                E::EmbeddedFile(EmbedError::Existence | EmbedError::MissingDescription, _) => {
                    self == Self::A4
                }
                _ => false,
            }
        }
    }

    fn requires_codepoint_mappings(self) -> bool {
        !matches!(self, Self::A1_B | Self::A2_B | Self::A3_B)
    }

    fn requires_tagging(self) -> bool {
        self.accessible()
    }

    fn requires_xmp_metadata_extension_schema(self) -> bool {
        !self.is_part(4)
    }

    fn uses_xmp_2005_predefined_schemas(self) -> bool {
        self.is_part(2) || self.is_part(3)
    }

    /// The name of the standard, such as `PDF/A-2b`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::A1_A => "PDF/A-1a",
            Self::A1_B => "PDF/A-1b",
            Self::A2_A => "PDF/A-2a",
            Self::A2_B => "PDF/A-2b",
            Self::A2_U => "PDF/A-2u",
            Self::A3_A => "PDF/A-3a",
            Self::A3_B => "PDF/A-3b",
            Self::A3_U => "PDF/A-3u",
            Self::A4 => "PDF/A-4",
            Self::A4F => "PDF/A-4f",
            Self::A4E => "PDF/A-4e",
        }
    }

    /// The oldest PDF version of the level.
    pub const fn min(self) -> Option<PdfVersion> {
        match self {
            Self::A4 | Self::A4F | Self::A4E => Some(PdfVersion::Pdf20),
            _ => Some(PdfVersion::Pdf14),
        }
    }

    /// The newest PDF version of the level.
    pub const fn max(self) -> PdfVersion {
        match self {
            Self::A1_A | Self::A1_B => PdfVersion::Pdf14,
            Self::A2_A | Self::A2_B | Self::A2_U | Self::A3_A | Self::A3_B | Self::A3_U => {
                PdfVersion::Pdf17
            }
            Self::A4 | Self::A4F | Self::A4E => PdfVersion::Pdf20,
        }
    }
}

/// A PDF/UA level.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types, missing_docs)]
pub enum Accessibility {
    UA1,
}

impl Accessibility {
    fn prohibits(self, error: &ValidationError) -> bool {
        use ValidationError as E;
        matches!(
            error,
            E::ContainsNotDefGlyph(..)
                | E::NoCodepointMapping(..)
                | E::InvalidCodepointMapping(..)
                | E::RestrictedLicense(_)
                | E::NoDocumentTitle
                | E::MissingAltText(_)
                | E::MissingHeadingTitle
                | E::MissingDocumentOutline
                | E::MissingAnnotationAltText(_)
                | E::MissingFieldAltName(_)
                | E::EmbeddedFile(EmbedError::MissingDescription, _)
                | E::MissingTagging
                | E::EmbeddedPDF(_)
                | E::RequiresNewerPdfVersion(..)
        )
    }

    fn write_xmp(self, xmp: &mut XmpWriter) {
        match self {
            Self::UA1 => {
                xmp.element("part", XmpNamespace::PDF_UA_ID).value(1);
            }
        }
    }

    fn extension_schemas(self) -> Vec<Schema> {
        // Needs to be updated if [`Self::write_xmp`] gains more properties.
        vec![
            builtin_schema(XmpNamespace::PDF_UA_ID).property(
                PropertyDescription::new(
                    "part",
                    SimpleType::Integer,
                    "Part Number of ISO 14289 (PDF/UA)",
                )
                .internal(),
            ),
        ]
    }

    /// The name of the standard.
    pub fn as_str(self) -> &'static str {
        "PDF/UA-1"
    }

    /// The oldest PDF version of the level.
    pub const fn min(self) -> Option<PdfVersion> {
        Some(PdfVersion::Pdf14)
    }

    /// The newest PDF version of the level.
    pub const fn max(self) -> PdfVersion {
        PdfVersion::Pdf17
    }
}

fn builtin_schema(namespace: XmpNamespace) -> Schema {
    Schema::new(Namespace::new(namespace.prefix(), namespace.url()))
        .name(format!("{} schema", namespace.name()))
}
