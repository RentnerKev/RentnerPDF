//! Custom XMP metadata (`meta.xmp`): the properties in the XMP packet, the
//! PDF/A extension schema that describes them, and the checks that keep
//! the PDF writer's XMP output from refusing a document at the end of a render.
mod common;

use common::{assert_error, contains, engine};
use rentnerpdf::{ErrorCode, RenderInput};

const DATE: &str = r#""creationDate":"2026-12-01T09:30:00+01:00""#;
const NAMESPACE: &str = "https://example.com/ns/archive/1.0/";

/// A one-page document whose `meta` has `xmp` and `standards`.
fn document(xmp: &str, standards: &str) -> String {
    format!(
        r#"{{"v":1,"meta":{{"title":"Letter",{DATE},"xmp":{xmp}}},"standards":[{standards}],"pages":[{{"children":[{{"t":"text","text":"Archived"}}]}}]}}"#
    )
}

/// An archive schema with one property of every value kind; `described`
/// adds a description to each.
fn archive(described: bool) -> String {
    let description = |text: &str| {
        if described {
            format!(r#","description":"{text}""#)
        } else {
            String::new()
        }
    };
    format!(
        r#"[{{"namespace":"{NAMESPACE}","prefix":"archive","name":"Archive schema","properties":[{{"name":"recordId","value":"R-2026-0042"{}}},{{"name":"pages","value":3{}}},{{"name":"ratio","value":0.5{}}},{{"name":"final","value":true{}}},{{"name":"tags","value":["letter","customer"]{}}}]}}]"#,
        description("The record in the archive"),
        description("The number of pages"),
        description("The share of scanned pages"),
        description("Whether the letter is final"),
        description("Search tags"),
    )
}

fn render(json: &str) -> Result<Vec<u8>, rentnerpdf::Error> {
    engine().render(RenderInput::new(json.as_bytes()))
}

/// Renders `json`, which must fail with `code` at `path`.
#[track_caller]
fn assert_refused(json: &str, code: ErrorCode, path: &str) -> rentnerpdf::Error {
    let error = render(json).expect_err("the render must fail");
    assert_error(&error, code, path);
    error
}

#[test]
fn custom_properties_are_written_to_the_xmp_packet() {
    let json = format!(
        r#"{{"v":1,"meta":{{"xmp":{}}},"pages":[{{}}]}}"#,
        archive(false)
    );
    let pdf = render(&json).expect("render");
    assert!(contains(&pdf, &format!(r#"xmlns:archive="{NAMESPACE}""#)));
    assert!(contains(
        &pdf,
        "<archive:recordId>R-2026-0042</archive:recordId>"
    ));
    assert!(contains(&pdf, "<archive:pages>3</archive:pages>"));
    assert!(contains(&pdf, "<archive:ratio>0.5</archive:ratio>"));
    assert!(contains(&pdf, "<archive:final>True</archive:final>"));
    assert!(contains(&pdf, "<rdf:li>customer</rdf:li>"));
    // Without a standard there is no extension schema.
    assert!(!contains(&pdf, "pdfaExtension:schemas"));
}

#[test]
fn pdf_a_describes_custom_properties_in_the_extension_schema() {
    for standard in ["pdf-a-1b", "pdf-a-2b", "pdf-a-3u"] {
        let json = document(&archive(true), &format!(r#""{standard}""#));
        let pdf = render(&json).unwrap_or_else(|error| panic!("{standard}: {error}"));
        assert!(
            contains(
                &pdf,
                &format!("<pdfaSchema:namespaceURI>{NAMESPACE}</pdfaSchema:namespaceURI>")
            ),
            "{standard}"
        );
        assert!(contains(
            &pdf,
            "<pdfaSchema:prefix>archive</pdfaSchema:prefix>"
        ));
        assert!(contains(
            &pdf,
            "<pdfaSchema:schema>Archive schema</pdfaSchema:schema>"
        ));
        for (name, value_type) in [
            ("recordId", "Text"),
            ("pages", "Integer"),
            ("ratio", "Real"),
            ("final", "Boolean"),
            ("tags", "seq Text"),
        ] {
            assert!(
                contains(
                    &pdf,
                    &format!("<pdfaProperty:name>{name}</pdfaProperty:name>")
                ),
                "{standard}: {name}"
            );
            assert!(
                contains(
                    &pdf,
                    &format!("<pdfaProperty:valueType>{value_type}</pdfaProperty:valueType>")
                ),
                "{standard}: {value_type}"
            );
        }
    }
}

#[test]
fn pdf_a_1_to_3_need_a_description_of_every_custom_property() {
    for standard in ["pdf-a-1b", "pdf-a-2b", "pdf-a-3b"] {
        let error = assert_refused(
            &document(&archive(false), &format!(r#""{standard}""#)),
            ErrorCode::StandardViolation,
            "meta.xmp[0].properties[0].description",
        );
        assert!(error.message().contains(standard), "{error}");
    }
    // PDF/A-4 has no extension schema; PDF/A-4f embeds a RELAX NG schema
    // of the described properties.
    render(&document(&archive(false), r#""pdf-a-4""#)).expect("pdf-a-4");
    let pdf = render(&document(&archive(true), r#""pdf-a-4f""#)).expect("pdf-a-4f");
    assert!(contains(&pdf, "<pdfaid:part>4</pdfaid:part>"));
}

#[test]
fn custom_xmp_renders_are_deterministic() {
    let json = document(&archive(true), r#""pdf-a-3b""#);
    assert_eq!(
        render(&json).expect("first"),
        render(&json).expect("second")
    );
}

#[test]
fn custom_xmp_fields_are_validated() {
    let property = r#"{"name":"recordId","value":"R-1"}"#;
    let schema = |namespace: &str, prefix: &str| {
        format!(r#"{{"namespace":"{namespace}","prefix":"{prefix}","properties":[{property}]}}"#)
    };
    let cases = [
        (
            format!("[{}]", schema("archive", "archive")),
            "meta.xmp[0].namespace",
        ),
        (
            format!("[{}]", schema("https://a b/", "archive")),
            "meta.xmp[0].namespace",
        ),
        (
            format!(
                "[{}]",
                schema("http://purl.org/dc/elements/1.1/", "archive")
            ),
            "meta.xmp[0].namespace",
        ),
        (
            format!(
                "[{}]",
                schema(
                    "urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#",
                    "inv"
                )
            ),
            "meta.xmp[0].namespace",
        ),
        (
            format!("[{},{}]", schema(NAMESPACE, "a"), schema(NAMESPACE, "b")),
            "meta.xmp[1].namespace",
        ),
        (
            format!("[{}]", schema(NAMESPACE, "a:b")),
            "meta.xmp[0].prefix",
        ),
        (
            format!("[{}]", schema(NAMESPACE, "1a")),
            "meta.xmp[0].prefix",
        ),
        (
            format!("[{}]", schema(NAMESPACE, "pdf")),
            "meta.xmp[0].prefix",
        ),
        (
            format!("[{}]", schema(NAMESPACE, "fx")),
            "meta.xmp[0].prefix",
        ),
        (
            format!("[{}]", schema(NAMESPACE, "xmlns")),
            "meta.xmp[0].prefix",
        ),
        (
            format!(
                "[{},{}]",
                schema(NAMESPACE, "a"),
                schema("urn:example:other#", "a")
            ),
            "meta.xmp[1].prefix",
        ),
        (
            format!(r#"[{{"namespace":"{NAMESPACE}","prefix":"a","properties":[]}}]"#),
            "meta.xmp[0].properties",
        ),
        (
            format!(
                r#"[{{"namespace":"{NAMESPACE}","prefix":"a","properties":[{{"name":"record id","value":"x"}}]}}]"#
            ),
            "meta.xmp[0].properties[0].name",
        ),
        (
            format!(
                r#"[{{"namespace":"{NAMESPACE}","prefix":"a","properties":[{property},{property}]}}]"#
            ),
            "meta.xmp[0].properties[1].name",
        ),
        (
            format!(
                r#"[{{"namespace":"{NAMESPACE}","prefix":"a","properties":[{{"name":"note","value":"a\u0007"}}]}}]"#
            ),
            "meta.xmp[0].properties[0].value",
        ),
        (
            format!(
                r#"[{{"namespace":"{NAMESPACE}","prefix":"a","properties":[{{"name":"tags","value":["a","b\u001b"]}}]}}]"#
            ),
            "meta.xmp[0].properties[0].value[1]",
        ),
        (
            format!(
                r#"[{{"namespace":"{NAMESPACE}","prefix":"a","name":"A\u0000","properties":[{property}]}}]"#
            ),
            "meta.xmp[0].name",
        ),
    ];
    for (xmp, path) in cases {
        assert_refused(&document(&xmp, ""), ErrorCode::InvalidDocument, path);
    }
    // A value of another kind fails while decoding.
    let object = format!(
        r#"[{{"namespace":"{NAMESPACE}","prefix":"a","properties":[{{"name":"x","value":{{"a":1}}}}]}}]"#
    );
    let error = render(&document(&object, "")).expect_err("object value");
    assert_eq!(error.code(), ErrorCode::InvalidDocument, "{error}");
    assert!(error.message().contains("a list of strings"), "{error}");
}

#[test]
fn markup_documents_take_custom_xmp() {
    let xmp = archive(false).replace('"', "&quot;");
    let markup = format!(
        r#"<rpdf-document creation-date="2026-12-01" xmp="{xmp}"><rpdf-page><rpdf-text>Archived</rpdf-text></rpdf-page></rpdf-document>"#
    );
    let pdf = engine()
        .render(RenderInput::markup(markup.as_bytes()))
        .expect("markup render");
    assert!(contains(
        &pdf,
        "<archive:recordId>R-2026-0042</archive:recordId>"
    ));
}
