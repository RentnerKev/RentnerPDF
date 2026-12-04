//! Custom XMP schemas (`meta.xmp`): checked while decoding, so the krilla
//! writer never meets a name or namespace it refuses, and written with
//! krilla's custom XMP API, which also writes the PDF/A extension schema
//! (PDF/A-1 to PDF/A-3) or the RELAX NG schema (PDF/A-4f and PDF/A-4e)
//! from the property descriptions.

use std::collections::HashSet;

use krilla::metadata::Metadata;
use krilla::metadata::xmp::{Namespace, PropertyDescription, Schema, SimpleType, Value, ValueType};

use super::{FACTUR_X_URI, is_forbidden_in_xml};
use crate::error::{Error, ErrorCode};
use crate::ir::{XmpSchema, XmpValue};

/// The namespaces krilla writes itself, as prefix and URI: the schemas of
/// the XMP specification, PDF/A, PDF/UA and PDF/X, and Factur-X.
const RESERVED: &[(&str, &str)] = &[
    ("rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#"),
    ("x", "adobe:ns:meta/"),
    ("dc", "http://purl.org/dc/elements/1.1/"),
    ("xmp", "http://ns.adobe.com/xap/1.0/"),
    ("xmpRights", "http://ns.adobe.com/xap/1.0/rights/"),
    ("stRef", "http://ns.adobe.com/xap/1.0/sType/ResourceRef#"),
    ("stEvt", "http://ns.adobe.com/xap/1.0/sType/ResourceEvent#"),
    ("stVer", "http://ns.adobe.com/xap/1.0/sType/Version#"),
    ("stJob", "http://ns.adobe.com/xap/1.0/sType/Job#"),
    ("xmpG", "http://ns.adobe.com/xap/1.0/g/"),
    ("stFnt", "http://ns.adobe.com/xap/1.0/sType/Font#"),
    ("stDim", "http://ns.adobe.com/xap/1.0/sType/Dimensions#"),
    ("xmpMM", "http://ns.adobe.com/xap/1.0/mm/"),
    ("xmpBJ", "http://ns.adobe.com/xap/1.0/bj/"),
    ("xmpTPg", "http://ns.adobe.com/xap/1.0/t/pg/"),
    ("xmpDM", "http://ns.adobe.com/xmp/1.0/DynamicMedia/"),
    ("xmpGImg", "http://ns.adobe.com/xap/1.0/g/img/"),
    ("pdf", "http://ns.adobe.com/pdf/1.3/"),
    ("xmpidq", "http://ns.adobe.com/xmp/Identifier/qual/1.0/"),
    ("pdfaid", "http://www.aiim.org/pdfa/ns/id/"),
    ("pdfuaid", "http://www.aiim.org/pdfua/ns/id/"),
    ("pdfxid", "http://www.npes.org/pdfx/ns/id/"),
    ("pdfaExtension", "http://www.aiim.org/pdfa/ns/extension/"),
    ("pdfaSchema", "http://www.aiim.org/pdfa/ns/schema#"),
    ("pdfaProperty", "http://www.aiim.org/pdfa/ns/property#"),
    ("pdfaType", "http://www.aiim.org/pdfa/ns/type#"),
    ("pdfaField", "http://www.aiim.org/pdfa/ns/field#"),
    ("fx", FACTUR_X_URI),
];

/// Checks the custom XMP schemas while decoding.
///
/// # Errors
///
/// [`ErrorCode::InvalidDocument`] at the offending field for a namespace
/// that is not a URI, reserved or used twice, a prefix that is not an XML
/// name, reserved or used twice, a schema without properties, a property
/// name that is not an XML name or used twice in its schema, and a text
/// with a character XML does not allow.
pub(super) fn validate(schemas: &[XmpSchema]) -> Result<(), Error> {
    let mut namespaces = HashSet::new();
    let mut prefixes = HashSet::new();
    for (index, schema) in schemas.iter().enumerate() {
        let path = format!("meta.xmp[{index}]");
        if !is_uri(&schema.namespace) {
            return Err(invalid(
                format!(
                    "the XMP namespace \"{}\" is not a URI like https://example.com/ns/archive/1.0/",
                    schema.namespace.escape_debug()
                ),
                format!("{path}.namespace"),
            ));
        }
        if let Some((prefix, _)) = RESERVED.iter().find(|(_, uri)| *uri == schema.namespace) {
            return Err(invalid(
                format!(
                    "the XMP namespace {} ({prefix}) is written by the engine; use the fields of meta or facturX for it, or a namespace of your own",
                    schema.namespace
                ),
                format!("{path}.namespace"),
            ));
        }
        if !namespaces.insert(schema.namespace.as_str()) {
            return Err(invalid(
                format!(
                    "the XMP namespace {} is used twice; put its properties into one schema",
                    schema.namespace
                ),
                format!("{path}.namespace"),
            ));
        }
        if !is_ncname(&schema.prefix) {
            return Err(invalid(
                format!(
                    "the XMP prefix \"{}\" is not an XML name without a colon, like archive",
                    schema.prefix.escape_debug()
                ),
                format!("{path}.prefix"),
            ));
        }
        if matches!(schema.prefix.as_str(), "xml" | "xmlns")
            || RESERVED.iter().any(|(prefix, _)| *prefix == schema.prefix)
        {
            return Err(invalid(
                format!(
                    "the XMP prefix {} is reserved for a namespace the engine writes",
                    schema.prefix
                ),
                format!("{path}.prefix"),
            ));
        }
        if !prefixes.insert(schema.prefix.as_str()) {
            return Err(invalid(
                format!("the XMP prefix {} is used twice", schema.prefix),
                format!("{path}.prefix"),
            ));
        }
        if let Some(name) = &schema.name {
            check_text(name, &format!("{path}.name"))?;
        }
        if schema.properties.is_empty() {
            return Err(invalid(
                "an XMP schema needs at least one property",
                format!("{path}.properties"),
            ));
        }
        let mut names = HashSet::new();
        for (index, property) in schema.properties.iter().enumerate() {
            let path = format!("{path}.properties[{index}]");
            if !is_ncname(&property.name) {
                return Err(invalid(
                    format!(
                        "the XMP property name \"{}\" is not an XML name without a colon, like recordId",
                        property.name.escape_debug()
                    ),
                    format!("{path}.name"),
                ));
            }
            if !names.insert(property.name.as_str()) {
                return Err(invalid(
                    format!(
                        "the XMP property {}:{} is set twice",
                        schema.prefix, property.name
                    ),
                    format!("{path}.name"),
                ));
            }
            match &property.value {
                XmpValue::Text(text) => check_text(text, &format!("{path}.value"))?,
                XmpValue::List(items) => {
                    for (index, item) in items.iter().enumerate() {
                        check_text(item, &format!("{path}.value[{index}]"))?;
                    }
                }
                XmpValue::Number(_) | XmpValue::Boolean(_) => {}
            }
            if let Some(description) = &property.description {
                check_text(description, &format!("{path}.description"))?;
            }
        }
    }
    Ok(())
}

/// Adds the validated custom XMP schemas to `metadata`: every property,
/// and the descriptions of those that have one.
pub(super) fn add(mut metadata: Metadata, schemas: &[XmpSchema]) -> Metadata {
    for schema in schemas {
        let namespace = Namespace::new(schema.prefix.as_str(), schema.namespace.as_str());
        let mut description = Schema::new(namespace.clone());
        if let Some(name) = &schema.name {
            description = description.name(name.as_str());
        }
        let mut described = false;
        for property in &schema.properties {
            let (value, value_type) = value(&property.value);
            if let Some(text) = &property.description {
                description = description.property(PropertyDescription::new(
                    property.name.as_str(),
                    value_type,
                    text.as_str(),
                ));
                described = true;
            }
            metadata =
                metadata.custom_xmp_property(namespace.property(property.name.as_str(), value));
        }
        if described {
            metadata = metadata.custom_xmp_schema(description);
        }
    }
    metadata
}

/// The krilla value of a property and its XMP value type.
fn value(value: &XmpValue) -> (Value, ValueType) {
    // Whole numbers up to 2^53 are exact in an f64, so the cast keeps them.
    const MAX_EXACT: f64 = 9_007_199_254_740_992.0;
    match value {
        XmpValue::Text(text) => (Value::Text(text.clone()), SimpleType::Text.into()),
        XmpValue::Number(number) if number.fract() == 0.0 && number.abs() <= MAX_EXACT => {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a whole number within ±2^53"
            )]
            let integer = *number as i64;
            (Value::Integer(integer), SimpleType::Integer.into())
        }
        XmpValue::Number(number) => (Value::Real(*number), SimpleType::Real.into()),
        XmpValue::Boolean(boolean) => (Value::Bool(*boolean), SimpleType::Boolean.into()),
        XmpValue::List(items) => (
            Value::OrderedArray(items.iter().cloned().map(Value::Text).collect()),
            ValueType::ordered_array(SimpleType::Text),
        ),
    }
}

fn invalid(message: impl Into<String>, path: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidDocument, message).at(path)
}

fn check_text(text: &str, path: &str) -> Result<(), Error> {
    if text.chars().any(is_forbidden_in_xml) {
        return Err(invalid(
            "the XMP text contains a control character, which metadata cannot hold",
            path,
        ));
    }
    Ok(())
}

/// An absolute URI as far as XMP needs one: a scheme (`https`, `urn`), a
/// colon and a rest without spaces, quotes, angle brackets or controls.
fn is_uri(uri: &str) -> bool {
    let Some((scheme, rest)) = uri.split_once(':') else {
        return false;
    };
    let mut scheme_chars = scheme.chars();
    scheme_chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        && !rest.is_empty()
        && uri.chars().all(|c| {
            !c.is_whitespace()
                && !c.is_control()
                && !is_forbidden_in_xml(c)
                && !matches!(c, '<' | '>' | '"' | '{' | '}' | '|' | '\\' | '^' | '`')
        })
}

/// An XML name without a colon (`NCName`, XML Namespaces 1.0).
fn is_ncname(name: &str) -> bool {
    fn is_start(c: char) -> bool {
        matches!(c,
            'A'..='Z' | '_' | 'a'..='z'
            | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
            | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}'
            | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}'
            | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}'
        )
    }
    fn is_part(c: char) -> bool {
        is_start(c)
            || matches!(c,
                '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}'
            )
    }
    let mut chars = name.chars();
    chars.next().is_some_and(is_start) && chars.all(is_part)
}

#[cfg(test)]
mod tests {
    use super::{is_ncname, is_uri};

    #[test]
    fn names_and_uris() {
        for name in ["archive", "recordId", "_x", "a-b.c1", "Ärger"] {
            assert!(is_ncname(name), "{name}");
        }
        for name in ["", "1a", "a:b", "a b", "-a"] {
            assert!(!is_ncname(name), "{name}");
        }
        for uri in [
            "https://example.com/ns/archive/1.0/",
            "urn:example:archive#",
            "http://example.com/ns#",
        ] {
            assert!(is_uri(uri), "{uri}");
        }
        for uri in [
            "",
            "archive",
            ":x",
            "1http://x",
            "https://a b",
            "https:",
            "x:<y>",
        ] {
            assert!(!is_uri(uri), "{uri}");
        }
    }
}
