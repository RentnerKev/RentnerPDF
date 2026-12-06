//! Custom XMP metadata: properties of the caller's own namespaces, written
//! to the document's XMP packet next to the fields of `meta`, for example
//! the identifiers of a document management system.

use crate::decode::wire::{ReadError, ReadJson, Reader, wire_struct};

/// The properties of one namespace. In PDF/A-1 to PDF/A-3 the engine also
/// writes the namespace's PDF/A extension schema, which describes every
/// property; PDF/A-4f and PDF/A-4e get a RELAX NG schema as an associated
/// file instead.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct XmpSchema {
    /// The namespace URI, for example `https://example.com/ns/archive/1.0/`;
    /// unique in the document. The namespaces of the XMP schemas the engine
    /// writes itself (Dublin Core, XMP Basic, Adobe PDF, PDF/A, PDF/UA,
    /// Factur-X and the others of the XMP specification) are reserved.
    pub namespace: String,
    /// The prefix in the XMP packet, for example `archive`: an XML name
    /// without a colon, unique in the document. The prefixes of the
    /// reserved namespaces, `xml` and `xmlns` are reserved.
    pub prefix: String,
    /// A human-readable name of the schema in the PDF/A extension schema;
    /// default `"<prefix> schema"`.
    pub name: Option<String>,
    /// The properties in the order they are written; at least one.
    pub properties: Vec<XmpProperty>,
}

/// A property of a custom XMP schema.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct XmpProperty {
    /// The property name, an XML name without a colon such as `recordId`;
    /// unique in its schema.
    pub name: String,
    /// The value: text, a number (`Integer` if it is whole, else `Real`), a
    /// boolean or an ordered list of texts (`seq Text`).
    pub value: XmpValue,
    /// What the property means. PDF/A-1 to PDF/A-3 need it for the PDF/A
    /// extension schema; without a standard it is not written.
    pub description: Option<String>,
}

/// The value of a custom XMP property.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(untagged))]
pub enum XmpValue {
    Text(String),
    Number(f64),
    Boolean(bool),
    List(Vec<String>),
}

wire_struct!(XmpSchema {
    namespace: "namespace" => required,
    prefix: "prefix" => required,
    name: "name" => optional,
    properties: "properties" => required,
});

wire_struct!(XmpProperty {
    name: "name" => required,
    value: "value" => required,
    description: "description" => optional,
});

impl ReadJson for XmpValue {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        match reader.peek() {
            Some(b'"') => reader.read().map(Self::Text),
            Some(b'-' | b'0'..=b'9') => reader.read::<f64>().map(Self::Number),
            Some(b't' | b'f') => reader.read().map(Self::Boolean),
            Some(b'[') => reader.read().map(Self::List),
            _ => Err(reader.expected("a string, a number, a boolean or a list of strings")),
        }
    }
}
