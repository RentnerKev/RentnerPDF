//! Setting document metadata.
//!
//! PDF allows for the inclusion of metadata in a PDF document. To do so,
//! create a [`Metadata`] object, set the data, and then include it
//! in the document via [`Document::set_metadata`].
//!
//! [`Document::set_metadata`]: crate::pdf::Document::set_metadata
mod custom;
mod extension_schema;
mod predefined;
mod relax_ng;
pub mod writer;
mod xml;
pub mod xmp;

use self::writer::{Namespace as XmpNamespace, RdfCollectionType, XmpWriter};
use crate::pdf::writer::types::TrappingStatus;
use crate::pdf::writer::{Name, Pdf, Ref, TextStr};
use std::borrow::Cow;
use std::cell::LazyCell;
use std::collections::BTreeMap;

use crate::pdf::configure::{Archival, Configuration, PdfVersion, ValidationError, Validators};
use crate::pdf::serialize::Serializer;

use self::custom::merge_schemas;
pub(crate) use self::extension_schema::write_extension_schemas;
use self::predefined::{is_predefined_pdfa_property, managed_schemas};
use self::xmp::{Namespace, Property, PropertyDescription, Schema, XmpError};

/// Metadata for a PDF document.
#[derive(Default, Clone, Debug)]
pub struct Metadata {
    pub(crate) title: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) creator: Option<String>,
    pub(crate) producer: Option<String>,
    pub(crate) keywords: Option<Vec<String>>,
    pub(crate) authors: Option<Vec<String>>,
    pub(crate) document_id: Option<String>,
    pub(crate) version_id: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) creation_date: Option<DateTime>,
    pub(crate) text_direction: Option<TextDirection>,
    pub(crate) page_layout: Option<PageLayout>,
    pub(crate) display_doc_title: bool,
    pub(crate) trapped: Option<bool>,
    pub(crate) custom_xmp_properties: Vec<Property>,
    pub(crate) custom_xmp_schemas: Vec<Schema>,
    pub(crate) custom_fields: BTreeMap<String, String>,
}

impl Metadata {
    /// Create new metadata.
    pub fn new() -> Self {
        Self {
            ..Default::default()
        }
    }

    /// The title of the document.
    pub fn title(mut self, title: String) -> Self {
        if !title.is_empty() {
            self.title = Some(title);
        }
        self
    }

    /// The description of the document.
    ///
    /// This should be a short, human-readable abstract, summary, or description
    /// of the topic of the document.
    pub fn description(mut self, description: String) -> Self {
        if !description.is_empty() {
            self.description = Some(description);
        }
        self
    }

    /// The keywords that describe the document.
    pub fn keywords(mut self, keywords: Vec<String>) -> Self {
        if !keywords.is_empty() {
            self.keywords = Some(keywords);
        }
        self
    }

    /// The main language of the document, as an RFC 3066 language tag.
    ///
    /// This property is required for some export modes, like for example PDF/A-3a.
    pub fn language(mut self, language: String) -> Self {
        if !language.is_empty() {
            self.language = Some(language);
        }
        self
    }

    /// The creator tool of the document.
    pub fn creator(mut self, creator: String) -> Self {
        if !creator.is_empty() {
            self.creator = Some(creator);
        }
        self
    }

    /// The producer tool of the document.
    pub fn producer(mut self, producer: String) -> Self {
        if !producer.is_empty() {
            self.producer = Some(producer);
        }
        self
    }

    /// The authors of the document.
    pub fn authors(mut self, authors: Vec<String>) -> Self {
        if !authors.is_empty() {
            self.authors = Some(authors);
        }
        self
    }

    /// The creation date of the document.
    pub fn creation_date(mut self, creation_date: DateTime) -> Self {
        self.creation_date = Some(creation_date);
        self
    }

    /// A document ID.
    ///
    /// This attribute will be used as an identifier for identifying
    /// different versions of the same document.
    pub fn document_id(mut self, document_id: String) -> Self {
        self.document_id = Some(document_id);
        self
    }

    /// A version ID.
    ///
    /// This attribute identifies a specific version of the document.
    pub fn version_id(mut self, version_id: String) -> Self {
        self.version_id = Some(version_id);
        self
    }

    /// The main text direction of the document.
    pub fn text_direction(mut self, text_direction: TextDirection) -> Self {
        self.text_direction = Some(text_direction);
        self
    }

    /// How the viewer should lay out the pages.
    pub fn page_layout(mut self, page_layout: PageLayout) -> Self {
        self.page_layout = Some(page_layout);
        self
    }

    /// Whether the viewer should show the title of the document in its title bar, rather
    /// than the file name.
    ///
    /// Validators that require it set it regardless.
    pub fn display_doc_title(mut self, display_doc_title: bool) -> Self {
        self.display_doc_title = display_doc_title;
        self
    }

    /// Whether the document has been trapped.
    ///
    /// If this is not set, the trapping status is unknown.
    pub fn trapped(mut self, trapped: bool) -> Self {
        self.trapped = Some(trapped);
        self
    }

    /// Add a custom XMP property.
    pub fn custom_xmp_property(mut self, property: Property) -> Self {
        self.custom_xmp_properties.push(property);
        self
    }

    /// Add a schema describing the properties of a custom XMP namespace.
    pub fn custom_xmp_schema(mut self, schema: Schema) -> Self {
        self.custom_xmp_schemas.push(schema);
        self
    }

    /// Add a custom field to the document information dictionary.
    ///
    /// If a field with the same name was already added, its value will be
    /// replaced. Returns `None` for empty names and names reserved for standard
    /// document information fields.
    ///
    /// **Note**: Custom fields are ignored when exporting to PDF/A-2, PDF/A-3 and
    /// PDF/A-4. PDF/A-2 and PDF/A-3 readers ignore the document information
    /// dictionary, and in PDF/A-4 it may only contain `ModDate`.
    #[must_use]
    pub fn custom_field(mut self, name: String, value: String) -> Option<Self> {
        if name.is_empty() || is_standard_document_info_field(&name) {
            return None;
        }

        self.custom_fields.insert(name, value);
        Some(self)
    }

    pub(crate) fn has_document_info(&self) -> bool {
        self.title.is_some()
            || self.producer.is_some()
            || self.keywords.is_some()
            || self.authors.is_some()
            || self.creator.is_some()
            || self.creation_date.is_some()
            || self.description.is_some()
            || self.trapped.is_some()
            || !self.custom_fields.is_empty()
    }

    pub(crate) fn serialize_xmp_metadata(
        &self,
        xmp: &mut XmpWriter,
        ser: &mut Serializer,
        instance_id: &str,
    ) -> Result<(), XmpError> {
        if let Some(title) = &self.title {
            xmp.element("title", XmpNamespace::DUBLIN_CORE)
                .language_alternative([(None, title.as_str())]);
        }

        if let Some(description) = &self.description {
            xmp.element("description", XmpNamespace::DUBLIN_CORE)
                .language_alternative([(None, description.as_str())]);
        }

        if let Some(keywords) = &self.keywords {
            let joined = keywords.join(", ");
            xmp.element("Keywords", XmpNamespace::ADOBE_PDF)
                .value(joined);
        }

        match &self.authors {
            Some(authors) if ser.settings.pdf_version() >= PdfVersion::Pdf20 => {
                // PDF 2.0+ deprecates the document information dictionary, so
                // we can use the array here.
                let mut sequence = xmp
                    .element("creator", XmpNamespace::DUBLIN_CORE)
                    .array(RdfCollectionType::Seq);
                for author in authors {
                    sequence.element().value(author);
                }
            }
            Some(authors) => {
                // Turns out that if the authors are given in both the document
                // information dictionary and the XMP metadata, Acrobat takes a
                // little bit of both: The first author from the document
                // information dictionary and the remaining authors from the XMP
                // metadata.
                //
                // To fix this for Acrobat, we could omit the remaining authors
                // or all metadata from the document information catalog (it is
                // optional) and only write XMP. However, not all other tools
                // (including Apple Preview) read the XMP data. This means we do
                // want to include all authors in the document information
                // dictionary.
                //
                // Thus, the only alternative is to fold all authors into a
                // single `<rdf:li>` in the XMP metadata. This is, in fact,
                // exactly what the PDF/A spec Part 1 section 6.7.3 has to say
                // about the matter. It's a bit weird to not use the array (and
                // it makes Acrobat show the author list in quotes), but there's
                // not much we can do about that.
                let joined = authors.join(", ");
                xmp.element("creator", XmpNamespace::DUBLIN_CORE)
                    .array(RdfCollectionType::Seq)
                    .element()
                    .value(joined);
            }
            None => {}
        }

        if let Some(creator) = &self.creator {
            xmp.element("CreatorTool", XmpNamespace::XMP).value(creator);
        }

        if let Some(producer) = &self.producer {
            xmp.element("Producer", XmpNamespace::ADOBE_PDF)
                .value(producer);
        }

        if let Some(version_id) = &self.version_id {
            xmp.element("VersionID", XmpNamespace::XMP_MEDIA)
                .value(version_id);
        }

        if let Some(lang) = &self.language {
            xmp.element("language", XmpNamespace::DUBLIN_CORE)
                .array(RdfCollectionType::Bag)
                .element()
                .value(lang);
        }

        if let Some(trapped) = self.trapped {
            xmp.element("Trapped", XmpNamespace::ADOBE_PDF)
                .value(if trapped { "True" } else { "False" });
        }

        if let Some(date) = self.creation_date.map(xmp_date) {
            xmp.element("ModifyDate", XmpNamespace::XMP).value(&date);
            xmp.element("CreateDate", XmpNamespace::XMP).value(&date);

            if ser
                .settings
                .validators()
                .requires_file_provenance_information()
            {
                let mut history = xmp
                    .element("History", XmpNamespace::XMP_MEDIA)
                    .array(RdfCollectionType::Seq);
                let use_instance_id = !ser
                    .settings
                    .validators()
                    .prohibits_instance_id_in_xmp_metadata();

                for action in ["saved", "converted"] {
                    let mut event = history.element().obj();
                    event
                        .element("action", XmpNamespace::RESOURCE_EVENT)
                        .value(action);
                    event
                        .element("when", XmpNamespace::RESOURCE_EVENT)
                        .value(&date);
                    if let ("converted", Some(creator)) = (action, &self.creator) {
                        event
                            .element("softwareAgent", XmpNamespace::RESOURCE_EVENT)
                            .value(creator);
                    }
                    if use_instance_id {
                        event
                            .element("instanceID", XmpNamespace::RESOURCE_EVENT)
                            .value(format!("{instance_id}_source"));
                    }
                }
            }
        } else {
            ser.register_validation_error(ValidationError::MissingDocumentDate);
        }

        self.serialize_custom_xmp(xmp, ser)
    }

    /// A RELAX NG schema describing the XMP metadata of the document.
    pub(crate) fn relax_ng_schema(&self) -> String {
        let schemas = merge_schemas(
            managed_schemas().iter().map(Cow::Borrowed),
            self.custom_xmp_schemas.iter().map(Cow::Borrowed),
        );
        let mut undescribed: Vec<(&Namespace, &str)> = vec![];
        for property in &self.custom_xmp_properties {
            let uri = property.namespace.uri();
            if !schemas
                .iter()
                .any(|s| s.namespace.uri() == uri && s.get(&property.name).is_some())
                && !undescribed
                    .iter()
                    .any(|(ns, name)| ns.uri() == uri && *name == property.name)
            {
                undescribed.push((&property.namespace, &property.name));
            }
        }

        relax_ng::relax_ng_schema(&schemas, &undescribed)
    }

    /// The attached schemas that need a PDF/A extension schema, without the
    /// descriptions of predefined properties.
    pub(crate) fn extension_schemas(&self, validators: Validators) -> Vec<Cow<'_, Schema>> {
        let xmp_2005 = validators.uses_xmp_2005_predefined_schemas();
        self.custom_xmp_schemas
            .iter()
            .filter_map(|schema| {
                let uri = schema.namespace.uri();
                let is_predefined = |desc: &PropertyDescription| {
                    is_predefined_pdfa_property(uri, &desc.name, xmp_2005)
                };
                if !schema.properties.iter().any(is_predefined) {
                    return Some(Cow::Borrowed(schema));
                }

                let mut schema = schema.clone();
                schema.properties.retain(|desc| !is_predefined(desc));
                (!schema.properties.is_empty()).then_some(Cow::Owned(schema))
            })
            .collect()
    }

    pub(crate) fn serialize_document_info(
        &self,
        ref_: &mut Ref,
        pdf: &mut Pdf,
        config: Configuration,
    ) {
        if config.validators().prohibits_info_dict() {
            return;
        }

        if self.has_document_info() {
            let ref_ = ref_.bump();
            let mut document_info = LazyCell::new(|| pdf.document_info(ref_));

            // ALl of those are deprecated in PDF 2.0 and will only be written
            // to the XMP metadata.
            if config.version() < PdfVersion::Pdf20 {
                if let Some(title) = &self.title {
                    document_info.title(TextStr(title));
                }

                if let Some(description) = &self.description {
                    document_info.subject(TextStr(description));
                }

                if let Some(keywords) = &self.keywords {
                    let joined = keywords.join(", ");
                    document_info.keywords(TextStr(&joined));
                }

                if let Some(authors) = &self.authors {
                    let joined = authors.join(", ");
                    document_info.author(TextStr(&joined));
                }

                if let Some(creator) = &self.creator {
                    document_info.creator(TextStr(creator));
                }

                if let Some(producer) = &self.producer {
                    document_info.producer(TextStr(producer));
                }

                if let Some(trapped) = self.trapped {
                    document_info.trapped(if trapped {
                        TrappingStatus::Trapped
                    } else {
                        TrappingStatus::NotTrapped
                    });
                }
            }

            if let Some(date_time) = self.creation_date {
                document_info.modified_date(pdf_date(date_time));
                document_info.creation_date(pdf_date(date_time));
            }

            // PDF/A-2 and PDF/A-3 readers ignore the information dictionary, so custom fields are not written there.
            if !matches!(
                config.validators().archival(),
                Some(
                    Archival::A2_A
                        | Archival::A2_B
                        | Archival::A2_U
                        | Archival::A3_A
                        | Archival::A3_B
                        | Archival::A3_U
                )
            ) {
                for (name, value) in &self.custom_fields {
                    document_info.pair(Name(name.as_bytes()), TextStr(value));
                }
            }
        }
    }
}

fn is_standard_document_info_field(name: &str) -> bool {
    matches!(
        name,
        "Title"
            | "Author"
            | "Subject"
            | "Keywords"
            | "Creator"
            | "Producer"
            | "CreationDate"
            | "ModDate"
            | "Trapped"
    )
}

/// A datetime. Invalid values will be clamped.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct DateTime {
    /// The year (0-9999).
    pub(crate) year: u16,
    /// The month (0-11).
    pub(crate) month: Option<u8>,
    /// The day (0-31).
    pub(crate) day: Option<u8>,
    /// The hour (0-23).
    pub(crate) hour: Option<u8>,
    /// The minute (0-59).
    pub(crate) minute: Option<u8>,
    /// The second (0-59).
    pub(crate) second: Option<u8>,
    /// The hour offset from UTC (-23 through 23).
    pub(crate) utc_offset_hour: Option<i8>,
    /// The minute offset from UTC (0-59). Will carry over the sign from
    /// `utc_offset_hour`.
    pub(crate) utc_offset_minute: u8,
}

impl DateTime {
    /// Create a new, minimal date. The year will be clamped within the range
    /// 0-9999.
    #[inline]
    pub fn new(year: u16) -> Self {
        Self {
            year: year.min(9999),
            month: None,
            day: None,
            hour: None,
            minute: None,
            second: None,
            utc_offset_hour: None,
            utc_offset_minute: 0,
        }
    }

    /// Add the month field. It will be clamped within the range 1-12.
    #[inline]
    pub fn month(mut self, month: u8) -> Self {
        self.month = Some(month.clamp(1, 12));
        self
    }

    /// Add the day field. It will be clamped within the range 1-31.
    #[inline]
    pub fn day(mut self, day: u8) -> Self {
        self.day = Some(day.clamp(1, 31));
        self
    }

    /// Add the hour field. It will be clamped within the range 0-23.
    #[inline]
    pub fn hour(mut self, hour: u8) -> Self {
        self.hour = Some(hour.min(23));
        self
    }

    /// Add the minute field. It will be clamped within the range 0-59.
    #[inline]
    pub fn minute(mut self, minute: u8) -> Self {
        self.minute = Some(minute.min(59));
        self
    }

    /// Add the second field. It will be clamped within the range 0-59.
    #[inline]
    pub fn second(mut self, second: u8) -> Self {
        self.second = Some(second.min(59));
        self
    }

    /// Add the offset from UTC in hours. If not specified, the time will be
    /// assumed to be local to the viewer's time zone. It will be clamped within
    /// the range -23-23.
    #[inline]
    pub fn utc_offset_hour(mut self, hour: i8) -> Self {
        self.utc_offset_hour = Some(hour.clamp(-23, 23));
        self
    }

    /// Add the offset from UTC in minutes. This will have the same sign as set in
    /// [`Self::utc_offset_hour`]. It will be clamped within the range 0-59.
    #[inline]
    pub fn utc_offset_minute(mut self, minute: u8) -> Self {
        self.utc_offset_minute = minute.min(59);
        self
    }
}

/// Converts a datetime to a pdf-writer date.
pub(crate) fn pdf_date(date_time: DateTime) -> crate::pdf::writer::Date {
    // We always assume a full date with all fields because for some reason
    // Acrobat doesn't like PDF/A-1 files without everything set.
    crate::pdf::writer::Date::new(date_time.year)
        .month(date_time.month.unwrap_or(1))
        .day(date_time.day.unwrap_or(1))
        .hour(date_time.hour.unwrap_or(0))
        .minute(date_time.minute.unwrap_or(0))
        .second(date_time.second.unwrap_or(0))
        .utc_offset_hour(date_time.utc_offset_hour.unwrap_or(0))
        .utc_offset_minute(date_time.utc_offset_minute)
}

/// Formats the full timestamp expected by PDF/A metadata.
fn xmp_date(datetime: DateTime) -> String {
    let timezone = if let Some(hour) = datetime.utc_offset_hour {
        let sign = if hour < 0 { '-' } else { '+' };
        format!(
            "{sign}{:02}:{:02}",
            hour.unsigned_abs(),
            datetime.utc_offset_minute
        )
    } else {
        "Z".to_owned()
    };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{timezone}",
        datetime.year,
        datetime.month.unwrap_or(1),
        datetime.day.unwrap_or(1),
        datetime.hour.unwrap_or(0),
        datetime.minute.unwrap_or(0),
        datetime.second.unwrap_or(0),
    )
}

/// The main text direction of the document.
#[allow(missing_docs)]
#[derive(Copy, Clone, Debug)]
pub enum TextDirection {
    LeftToRight,
    RightToLeft,
}

impl TextDirection {
    pub(crate) fn to_pdf(self) -> crate::pdf::writer::types::Direction {
        match self {
            TextDirection::LeftToRight => crate::pdf::writer::types::Direction::L2R,
            TextDirection::RightToLeft => crate::pdf::writer::types::Direction::R2L,
        }
    }
}

/// How the viewer should lay out the pages.
#[derive(Copy, Clone, Debug)]
pub enum PageLayout {
    /// Only a single page at a time.
    SinglePage,
    /// A single, continuously scrolling column of pages.
    OneColumn,
    /// Two continuously scrolling columns of pages, laid out with odd-numbered
    /// pages on the left.
    TwoColumnLeft,
    /// Two continuously scrolling columns of pages, laid out with odd-numbered
    /// pages on the right (like in a left-bound book).
    TwoColumnRight,
    /// Only two pages are visible at a time, laid out with odd-numbered pages
    /// on the left. PDF 1.5+.
    TwoPageLeft,
    /// Only two pages are visible at a time, laid out with odd-numbered pages
    /// on the right (like in a left-bound book). PDF 1.5+.
    TwoPageRight,
}

impl PageLayout {
    pub(crate) fn to_pdf(self) -> crate::pdf::writer::types::PageLayout {
        match self {
            PageLayout::SinglePage => crate::pdf::writer::types::PageLayout::SinglePage,
            PageLayout::OneColumn => crate::pdf::writer::types::PageLayout::OneColumn,
            PageLayout::TwoColumnLeft => crate::pdf::writer::types::PageLayout::TwoColumnLeft,
            PageLayout::TwoColumnRight => crate::pdf::writer::types::PageLayout::TwoColumnRight,
            PageLayout::TwoPageLeft => crate::pdf::writer::types::PageLayout::TwoPageLeft,
            PageLayout::TwoPageRight => crate::pdf::writer::types::PageLayout::TwoPageRight,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::Metadata;
    use super::xmp::{Namespace, PropertyDescription, Schema, SimpleType, Value};

    #[test]
    fn relax_ng_prefixes_dont_collide_with_custom_prefixes() {
        let rng = Metadata::new()
            .custom_xmp_property(
                Namespace::new("ui", "http://example.com/ui#").property("label", "Label"),
            )
            .custom_xmp_property(
                Namespace::new("rng", "http://example.com/rng#").property("grammar", "Grammar"),
            )
            .relax_ng_schema();

        assert!(rng.contains(r#"<grammar xmlns="http://relaxng.org/ns/structure/1.0""#));
        assert!(rng.contains(r#"xmlns:ui="http://example.com/ui#""#));
        assert!(rng.contains(r#"xmlns:rng="http://example.com/rng#""#));
        assert!(
            rng.contains(r#"xmlns:ui1="http://ns.iso.org/iso-16684-2/xmp-schema-ui-info/1.0""#)
        );
        assert!(rng.contains("<ui1:label"));
        assert!(!rng.contains("xmpmeta"));
    }

    #[test]
    fn relax_ng_describes_trapped() {
        let rng = Metadata::new()
            .trapped(true)
            .custom_xmp_property(
                Namespace::new("ex", "http://example.com/ex#").property("kind", "private"),
            )
            .relax_ng_schema();

        assert!(rng.contains(r#"<element name="pdf:Trapped">"#));
    }

    #[test]
    fn relax_ng_expects_uris_as_resources() {
        let ns = Namespace::new("ex", "http://example.com/ex#");
        let rng = Metadata::new()
            .custom_xmp_schema(Schema::new(ns.clone()).property(PropertyDescription::new(
                "policy",
                SimpleType::Uri,
                "Policy",
            )))
            .custom_xmp_property(ns.property("policy", Value::uri("https://example.com/")))
            .relax_ng_schema();

        assert!(rng.contains(
            r#"<define name="ISO16684-1.Types.Base.URI" combine="choice"><attribute name="rdf:resource"><text/></attribute></define>"#
        ));
    }

    #[test]
    fn custom_field_returns_none_for_ignored_names() {
        assert!(
            Metadata::new()
                .custom_field(String::new(), "value".to_string())
                .is_none()
        );
        assert!(
            Metadata::new()
                .custom_field("Title".to_string(), "value".to_string())
                .is_none()
        );

        let metadata = Metadata::new()
            .custom_field("CustomField".to_string(), "value".to_string())
            .unwrap();
        assert_eq!(
            metadata
                .custom_fields
                .get("CustomField")
                .map(String::as_str),
            Some("value")
        );
    }
}
