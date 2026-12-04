//! Custom XMP metadata: properties of the caller's own namespaces, written
//! to the document's XMP packet next to the fields of `meta`, for example
//! the identifiers of a document management system.

use std::fmt;

use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

/// The properties of one namespace. In PDF/A-1 to PDF/A-3 the engine also
/// writes the namespace's PDF/A extension schema, which describes every
/// property; PDF/A-4f and PDF/A-4e get a RELAX NG schema as an associated
/// file instead.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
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
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub name: Option<String>,
    /// The properties in the order they are written; at least one.
    pub properties: Vec<XmpProperty>,
}

/// A property of a custom XMP schema.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct XmpProperty {
    /// The property name, an XML name without a colon such as `recordId`;
    /// unique in its schema.
    pub name: String,
    /// The value: text, a number (`Integer` if it is whole, else `Real`), a
    /// boolean or an ordered list of texts (`seq Text`).
    pub value: XmpValue,
    /// What the property means. PDF/A-1 to PDF/A-3 need it for the PDF/A
    /// extension schema; without a standard it is not written.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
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

impl<'de> Deserialize<'de> for XmpValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ValueVisitor;

        impl<'de> Visitor<'de> for ValueVisitor {
            type Value = XmpValue;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string, a number, a boolean or a list of strings")
            }

            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Self::Value, E> {
                Ok(XmpValue::Text(text.to_owned()))
            }

            fn visit_string<E: serde::de::Error>(self, text: String) -> Result<Self::Value, E> {
                Ok(XmpValue::Text(text))
            }

            fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<Self::Value, E> {
                Ok(XmpValue::Boolean(value))
            }

            // JSON numbers are f64 in JavaScript; larger integers lose
            // precision there too.
            fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(XmpValue::Number(value as f64))
            }

            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(XmpValue::Number(value as f64))
            }

            fn visit_f64<E: serde::de::Error>(self, value: f64) -> Result<Self::Value, E> {
                Ok(XmpValue::Number(value))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut items = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(64));
                while let Some(item) = seq.next_element::<String>()? {
                    items.push(item);
                }
                Ok(XmpValue::List(items))
            }
        }

        deserializer.deserialize_any(ValueVisitor)
    }
}
