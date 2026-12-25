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
    assert!(rng.contains(r#"xmlns:ui1="http://ns.iso.org/iso-16684-2/xmp-schema-ui-info/1.0""#));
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
