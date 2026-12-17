//! Custom properties in the XMP packet: what is written, and what is refused.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use super::{check_name, custom_xmp_date};
use crate::pdf::Error;
use crate::pdf::configure::{Archival, ConfigurationBuilder, ValidationError};
use crate::pdf::document::Document;
use crate::pdf::metadata::xmp::{
    Namespace, PredefinedStruct, Property, PropertyDescription, Schema, SimpleType, StructType,
    Value, ValueType, XmpError,
};
use crate::pdf::metadata::{DateTime, Metadata};
use crate::pdf::serialize::SerializeSettings;

const URI: &str = "https://example.com/ns/my/";

fn my() -> Namespace {
    Namespace::new("my", URI)
}

fn packet(metadata: Metadata) -> Result<String, XmpError> {
    let mut document = Document::new();
    document.set_metadata(metadata);
    match document.finish() {
        Ok(pdf) => {
            let pdf = String::from_utf8_lossy(&pdf).into_owned();
            let (start, end) = (
                pdf.find("<x:xmpmeta").unwrap(),
                pdf.find("</x:xmpmeta>").unwrap(),
            );
            Ok(pdf[start..end].to_owned())
        }
        Err(Error::Xmp(error)) => Err(error),
        Err(error) => panic!("{error:?}"),
    }
}

fn with_value(value: Value) -> Result<String, XmpError> {
    packet(Metadata::new().custom_xmp_property(my().property("Value", value)))
}

/// The packet of a property with a described type.
fn with_type(value_type: impl Into<ValueType>, value: Value) -> Result<String, XmpError> {
    let description = PropertyDescription::new("Value", value_type, "A value");
    let metadata = Metadata::new()
        .custom_xmp_schema(Schema::new(my()).property(description))
        .custom_xmp_property(my().property("Value", value));
    packet(metadata)
}

#[test]
fn custom_dates_keep_their_precision() {
    let date = DateTime::new(2024);
    assert_eq!(custom_xmp_date(date), "2024");
    assert_eq!(custom_xmp_date(date.day(3)), "2024");
    assert_eq!(custom_xmp_date(date.month(5)), "2024-05");
    assert_eq!(custom_xmp_date(date.month(5).hour(10)), "2024-05");

    let day = date.month(5).day(3);
    assert_eq!(custom_xmp_date(day), "2024-05-03");
    assert_eq!(custom_xmp_date(day.utc_offset_hour(2)), "2024-05-03");
    assert_eq!(custom_xmp_date(day.hour(10)), "2024-05-03T10:00");
    assert_eq!(
        custom_xmp_date(day.hour(10).minute(30).second(15)),
        "2024-05-03T10:30:15"
    );
    assert_eq!(
        custom_xmp_date(day.hour(10).minute(30).utc_offset_hour(2)),
        "2024-05-03T10:30+02:00"
    );
    assert_eq!(
        custom_xmp_date(day.hour(10).utc_offset_hour(-3).utc_offset_minute(30)),
        "2024-05-03T10:00-03:30"
    );
    assert_eq!(
        custom_xmp_date(day.hour(10).utc_offset_hour(0)),
        "2024-05-03T10:00+00:00"
    );
}

#[test]
fn every_kind_of_value_is_written() {
    let text = || Value::text("a < b");
    for (value, expected) in [
        (text(), "<my:Value>a &lt; b</my:Value>"),
        (Value::Bool(true), "<my:Value>True</my:Value>"),
        (Value::Bool(false), "<my:Value>False</my:Value>"),
        (Value::Integer(-5), "<my:Value>-5</my:Value>"),
        (Value::Real(1.5), "<my:Value>1.5</my:Value>"),
        (Value::Rational(3, 4), "<my:Value>3/4</my:Value>"),
        (
            Value::Date(DateTime::new(2024).month(2)),
            "<my:Value>2024-02</my:Value>",
        ),
        (
            Value::uri("https://example.com/?a&b"),
            r#"<my:Value rdf:resource="https://example.com/?a&amp;b"/>"#,
        ),
        (
            Value::OrderedArray(vec![text(), Value::Integer(1)]),
            "<my:Value><rdf:Seq><rdf:li>a &lt; b</rdf:li><rdf:li>1</rdf:li></rdf:Seq></my:Value>",
        ),
        (
            Value::UnorderedArray(vec![text()]),
            "<my:Value><rdf:Bag><rdf:li>a &lt; b</rdf:li></rdf:Bag></my:Value>",
        ),
        (
            Value::AlternativeArray(vec![text()]),
            "<my:Value><rdf:Alt><rdf:li>a &lt; b</rdf:li></rdf:Alt></my:Value>",
        ),
        (
            Value::LanguageAlternative(vec![
                (None, "Hello".into()),
                (Some("de-DE".into()), "Hallo".into()),
            ]),
            r#"<my:Value><rdf:Alt><rdf:li xml:lang="x-default">Hello</rdf:li><rdf:li xml:lang="de-DE">Hallo</rdf:li></rdf:Alt></my:Value>"#,
        ),
        (
            Value::Struct(vec![my().property("Inner", text())]),
            r#"<my:Value rdf:parseType="Resource"><my:Inner>a &lt; b</my:Inner></my:Value>"#,
        ),
    ] {
        let packet = with_value(value.clone()).unwrap();
        assert!(packet.contains(expected), "{value:?}: {packet}");
        assert!(packet.contains(&format!(r#"xmlns:my="{URI}""#)), "{packet}");
    }
    for value in [
        Value::Real(f64::NAN),
        Value::Real(f64::INFINITY),
        Value::Rational(1, 0),
        Value::OrderedArray(vec![Value::Rational(1, 0)]),
    ] {
        assert_eq!(
            with_value(value),
            Err(XmpError::InvalidNumber("Value".into()))
        );
    }
    for language in ["", "de_DE", "1x", "de-"] {
        let value = Value::LanguageAlternative(vec![(Some(language.into()), "Text".into())]);
        assert_eq!(
            with_value(value),
            Err(XmpError::InvalidValue("Value".into()))
        );
    }
}

#[test]
fn values_must_have_the_described_type() {
    use SimpleType as S;
    let text = Value::text;
    let date = || Value::Date(DateTime::new(2024));
    let choices = || {
        vec![
            "a".to_owned(),
            "2".to_owned(),
            "True".to_owned(),
            "1.5".to_owned(),
        ]
    };
    let cases: [(ValueType, Vec<Value>, Vec<Value>); 18] = [
        (S::Text.into(), vec![text("")], vec![Value::Integer(1)]),
        (
            S::Boolean.into(),
            vec![Value::Bool(true)],
            vec![text("True")],
        ),
        (
            S::Integer.into(),
            vec![Value::Integer(1)],
            vec![Value::Real(1.0)],
        ),
        (
            S::Real.into(),
            vec![Value::Real(1.0), Value::Integer(1)],
            vec![Value::Rational(1, 2)],
        ),
        (
            S::Rational.into(),
            vec![Value::Rational(1, 2)],
            vec![text("1/2")],
        ),
        (S::Date.into(), vec![date()], vec![text("2024")]),
        (S::Uri.into(), vec![Value::uri("a:b")], vec![text("a:b")]),
        (S::Url.into(), vec![Value::uri("a:b")], vec![date()]),
        (
            S::Locale.into(),
            vec![text("de"), text("en-US")],
            vec![text(""), text("e1"), text("en-"), text("en_US")],
        ),
        (
            S::MimeType.into(),
            vec![text("image/png"), text("image/svg+xml")],
            vec![
                text("png"),
                text("picture/png"),
                text("image/"),
                text("image/svg+"),
            ],
        ),
        (
            S::Guid.into(),
            vec![text("uuid:1")],
            vec![Value::uri("uuid:1")],
        ),
        (
            ValueType::OpenChoice(S::Text, choices()),
            vec![text("a"), text("other")],
            vec![Value::Bool(true)],
        ),
        (
            ValueType::ClosedChoice(S::Text, choices()),
            vec![text("a")],
            vec![text("other")],
        ),
        (
            ValueType::ClosedChoice(S::Integer, choices()),
            vec![Value::Integer(2)],
            vec![Value::Integer(3)],
        ),
        (
            ValueType::ClosedChoice(S::Real, choices()),
            vec![Value::Real(1.5)],
            vec![Value::Real(1.0)],
        ),
        (
            ValueType::ClosedChoice(S::Boolean, choices()),
            vec![Value::Bool(true)],
            vec![Value::Bool(false)],
        ),
        (
            ValueType::ClosedChoice(S::Date, choices()),
            vec![],
            vec![date()],
        ),
        (
            ValueType::LanguageAlternative,
            vec![Value::LanguageAlternative(vec![(None, "a".into())])],
            vec![Value::AlternativeArray(vec![text("a")])],
        ),
    ];
    for (value_type, valid, invalid) in cases {
        for value in valid {
            let result = with_type(value_type.clone(), value.clone());
            assert!(result.is_ok(), "{value_type:?} {value:?}: {result:?}");
        }
        for value in invalid {
            let result = with_type(value_type.clone(), value.clone());
            let expected = Err(XmpError::InvalidValue("Value".into()));
            assert_eq!(result, expected, "{value_type:?} {value:?}");
        }
    }
    let ordered = ValueType::ordered_array(S::Integer);
    let unordered = ValueType::unordered_array(S::Integer);
    let alternative = ValueType::AlternativeArray(Box::new(S::Integer.into()));
    let numbers = || vec![Value::Integer(1), Value::Integer(2)];
    assert!(with_type(ordered.clone(), Value::OrderedArray(numbers())).is_ok());
    assert!(with_type(unordered.clone(), Value::UnorderedArray(numbers())).is_ok());
    assert!(with_type(alternative.clone(), Value::AlternativeArray(numbers())).is_ok());
    for (value_type, value) in [
        (ordered.clone(), Value::UnorderedArray(numbers())),
        (unordered, Value::AlternativeArray(numbers())),
        (alternative, Value::OrderedArray(numbers())),
        (
            ordered,
            Value::OrderedArray(vec![Value::Integer(1), text("2")]),
        ),
    ] {
        let result = with_type(value_type, value);
        assert_eq!(result, Err(XmpError::InvalidValue("Value".into())));
    }
}

#[test]
fn structures_must_have_the_described_fields() {
    let fields = Namespace::new("part", "https://example.com/ns/part/");
    let part = StructType::new(fields.clone(), "Part", "A part")
        .field(PropertyDescription::new("Number", SimpleType::Integer, "Its number").required())
        .field(PropertyDescription::new(
            "Name",
            SimpleType::Text,
            "Its name",
        ));
    let part = ValueType::Struct(Arc::new(part));
    let number = || fields.property("Number", Value::Integer(7));
    let name = || fields.property("Name", Value::text("Wheel"));
    let packet = with_type(part.clone(), Value::Struct(vec![number(), name()])).unwrap();
    assert!(packet.contains("<part:Number>7</part:Number><part:Name>Wheel</part:Name>"));
    let list = ValueType::ordered_array(part.clone());
    let value = Value::OrderedArray(vec![Value::Struct(vec![number()])]);
    assert!(with_type(list, value).is_ok());
    let invalid = || Err(XmpError::InvalidValue("Value".into()));
    for (fields, expected) in [
        (
            vec![name()],
            Err(XmpError::MissingProperty("Number".into())),
        ),
        (
            vec![number(), number()],
            Err(XmpError::DuplicateProperty("part:Number".into())),
        ),
        (vec![fields.property("Number", Value::text("7"))], invalid()),
        (
            vec![number(), fields.property("Size", Value::Integer(1))],
            invalid(),
        ),
        (vec![my().property("Number", Value::Integer(7))], invalid()),
    ] {
        assert_eq!(with_type(part.clone(), Value::Struct(fields)), expected);
    }
    assert_eq!(with_type(part, Value::Integer(7)), invalid());
    let dimensions = Namespace::new("stDim", "http://ns.adobe.com/xap/1.0/sType/Dimensions#");
    let value = |width: Value| {
        Value::Struct(vec![
            dimensions.property("w", width),
            dimensions.property("h", Value::Real(2.0)),
            dimensions.property("unit", Value::text("mm")),
        ])
    };
    let packet = with_type(PredefinedStruct::Dimensions, value(Value::Real(1.5))).unwrap();
    assert!(packet.contains("<stDim:w>1.5</stDim:w>"), "{packet}");
    let result = with_type(PredefinedStruct::Dimensions, value(Value::text("wide")));
    assert_eq!(result, invalid());
}

#[test]
fn namespaces_and_names_must_be_unambiguous() {
    let value = || Value::Integer(1);
    let property = |prefix: &str, uri: &str, name: &str| {
        Property::new(Namespace::new(prefix, uri), name, value())
    };
    let other = "https://example.com/ns/other/";
    for (first, second, expected) in [
        (
            property("my", URI, "A"),
            property("mine", URI, "B"),
            XmpError::ConflictingNamespace(URI.into()),
        ),
        (
            property("my", URI, "A"),
            property("my", other, "B"),
            XmpError::ConflictingPrefix("my".into()),
        ),
        (
            property("my", URI, "A"),
            property("my", URI, "A"),
            XmpError::DuplicateProperty("my:A".into()),
        ),
        (
            property("my", URI, "A"),
            property("xml", other, "A"),
            XmpError::ReservedPrefix("xml".into()),
        ),
        (
            property("my", URI, "A"),
            property("dc", other, "A"),
            XmpError::ReservedPrefix("dc".into()),
        ),
        (
            property("my", URI, "A"),
            property("my", URI, "a b"),
            XmpError::InvalidName("a b".into()),
        ),
        (
            property("my", URI, "A"),
            property("1", other, "A"),
            XmpError::InvalidName("1".into()),
        ),
        (
            property("my", URI, "A"),
            property("any", "http://purl.org/dc/elements/1.1/", "title"),
            XmpError::ManagedProperty("dc:title".into()),
        ),
    ] {
        let metadata = Metadata::new()
            .custom_xmp_property(first)
            .custom_xmp_property(second);
        assert_eq!(packet(metadata), Err(expected));
    }
    // Known namespaces get their usual prefix.
    let source = Property::new(
        Namespace::new("any", "http://purl.org/dc/elements/1.1/"),
        "source",
        Value::text("Book"),
    );
    let written = packet(Metadata::new().custom_xmp_property(source)).unwrap();
    assert!(written.contains("<dc:source>Book</dc:source>"), "{written}");
    let schemas = Metadata::new()
        .custom_xmp_schema(Schema::new(my()))
        .custom_xmp_schema(Schema::new(my()));
    assert_eq!(packet(schemas), Err(XmpError::DuplicateSchema(URI.into())));
    let required = PropertyDescription::new("Id", SimpleType::Text, "An id").required();
    let schema = Metadata::new().custom_xmp_schema(Schema::new(my()).property(required));
    assert_eq!(packet(schema), Err(XmpError::MissingProperty("Id".into())));
    for name in ["_a", "Größe", "a-1.b", "日本"] {
        assert_eq!(check_name(name), Ok(()));
    }
    for name in ["", "-a", "a:b", "a/b"] {
        assert_eq!(check_name(name), Err(XmpError::InvalidName(name.into())));
    }
}

#[test]
fn archives_need_descriptions_of_custom_properties() {
    let write = |metadata: Metadata| {
        let configuration = ConfigurationBuilder::new()
            .with_archival_validator(Archival::A2_B)
            .finish()
            .unwrap();
        let mut document = Document::new_with(SerializeSettings {
            configuration,
            ..SerializeSettings::default()
        });
        document.set_metadata(metadata.creation_date(DateTime::new(2024)));
        let (pdf, report) = document.finish_relaxed().unwrap();
        let missing = report.into_iter().any(|(error, _)| {
            let property = ValidationError::MissingXmpPropertyDescription {
                namespace_uri: URI.into(),
                property_name: "Number".into(),
            };
            error == property
        });
        (String::from_utf8_lossy(&pdf).into_owned(), missing)
    };
    let metadata =
        || Metadata::new().custom_xmp_property(my().property("Number", Value::Integer(5)));
    assert!(write(metadata()).1);
    let number = PropertyDescription::new("Number", SimpleType::Integer, "The invoice number");
    let schema = Schema::new(my()).name("Invoices").property(number);
    let (pdf, missing) = write(metadata().custom_xmp_schema(schema));
    assert!(!missing);
    for part in [
        "<my:Number>5</my:Number>",
        "<pdfaSchema:schema>Invoices</pdfaSchema:schema>",
        "<pdfaSchema:prefix>my</pdfaSchema:prefix>",
        "<pdfaProperty:name>Number</pdfaProperty:name>",
        "<pdfaProperty:valueType>Integer</pdfaProperty:valueType>",
        "<pdfaProperty:description>The invoice number</pdfaProperty:description>",
    ] {
        assert!(pdf.contains(part), "no {part}");
    }
}
