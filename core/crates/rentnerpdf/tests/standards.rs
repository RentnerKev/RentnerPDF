//! PDF/A output, attachments and the Factur-X descriptor (Phase 5),
//! checked in the PDF objects and the XMP metadata. veraPDF and Mustang
//! validate the output in CI (`.github/workflows/standards.yml`).
mod common;

use common::{contains, engine, fixture, page_count};
use rentnerpdf::{ErrorCode, RenderInput};

const DATE: &str = r#""creationDate":"2026-12-01T09:30:00+01:00""#;

/// A one-page document with the given document fields (JSON, after `v`)
/// and a line of text.
fn document(fields: &str) -> String {
    format!(
        r#"{{"v":1,{fields}"pages":[{{"className":"p-[20mm]","children":[{{"t":"text","text":"Invoice 2026-0042"}}]}}]}}"#
    )
}

fn meta(extra: &str) -> String {
    format!(r#""meta":{{"title":"Invoice",{DATE}{extra}}},"#)
}

fn render(json: &str, assets: Vec<Vec<u8>>) -> Result<Vec<u8>, rentnerpdf::Error> {
    engine().render(RenderInput::new(json.as_bytes()).with_assets(assets))
}

fn xml() -> Vec<u8> {
    b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><invoice/>".to_vec()
}

fn error(result: Result<Vec<u8>, rentnerpdf::Error>) -> rentnerpdf::Error {
    result.expect_err("the render must fail")
}

fn assert_error(error: &rentnerpdf::Error, code: ErrorCode, path: &str) {
    assert_eq!(error.code(), code, "{error}");
    assert_eq!(error.path(), Some(path), "{error}");
}

fn attachment(fields: &str) -> String {
    format!(r#""attachments":[{{"asset":0,"name":"factur-x.xml"{fields}}}],"#)
}

const FULL_ATTACHMENT: &str =
    r#","mimeType":"text/xml","description":"Factur-X invoice","relationship":"Alternative""#;

#[test]
fn pdf_a_writes_the_conformance_level_an_output_intent_and_xmp() {
    for (standard, part, level) in [
        ("pdf-a-2b", "2", "B"),
        ("pdf-a-2u", "2", "U"),
        ("pdf-a-3b", "3", "B"),
        ("pdf-a-3u", "3", "U"),
    ] {
        let json = document(&format!(r#"{}"standards":["{standard}"],"#, meta("")));
        let pdf = render(&json, Vec::new()).expect(standard);
        assert_eq!(page_count(&pdf), 1);
        assert!(
            contains(&pdf, &format!("<pdfaid:part>{part}</pdfaid:part>")),
            "{standard}: part"
        );
        assert!(
            contains(
                &pdf,
                &format!("<pdfaid:conformance>{level}</pdfaid:conformance>")
            ),
            "{standard}: conformance"
        );
        assert!(
            contains(&pdf, "/OutputIntents"),
            "{standard}: output intent"
        );
        assert!(contains(&pdf, "/S/GTS_PDFA1"), "{standard}: PDF/A intent");
        assert!(
            contains(&pdf, "/DestOutputProfile"),
            "{standard}: ICC profile"
        );
        assert!(contains(&pdf, "<dc:title>"), "{standard}: XMP title");
        assert!(
            contains(&pdf, "2026-12-01T09:30:00+01:00"),
            "{standard}: XMP date"
        );
    }
}

#[test]
fn documents_without_a_standard_have_no_pdf_a_parts() {
    let pdf = render(&document(&meta("")), Vec::new()).expect("render");
    assert!(!contains(&pdf, "pdfaid:part"));
    assert!(!contains(&pdf, "/OutputIntents"));
}

#[test]
fn pdf_a_renders_are_deterministic() {
    let json = document(&format!(
        r#"{}"standards":["pdf-a-3b"],{}"facturX":{{"conformanceLevel":"EN 16931"}},"#,
        meta(""),
        attachment(FULL_ATTACHMENT)
    ));
    let first = render(&json, vec![xml()]).expect("render");
    for _ in 0..3 {
        assert_eq!(render(&json, vec![xml()]).expect("render"), first);
    }
}

#[test]
fn attachments_carry_their_relationship_mime_type_description_and_date() {
    let json = document(&format!(
        r#"{}"standards":["pdf-a-3b"],{}"#,
        meta(""),
        attachment(&format!(
            r#"{FULL_ATTACHMENT},"modificationDate":"2026-11-30T18:00:00Z""#
        ))
    ));
    let pdf = render(&json, vec![xml()]).expect("render");
    assert!(contains(&pdf, "/EmbeddedFiles"));
    assert!(contains(&pdf, "(factur-x.xml)"));
    assert!(contains(&pdf, "/AFRelationship/Alternative"));
    assert!(contains(&pdf, "/Subtype/text#2Fxml"));
    assert!(contains(&pdf, "/Desc(Factur-X invoice)"));
    assert!(contains(&pdf, "/ModDate(D:20261130180000Z"));
    // The catalog lists the file as associated with the document.
    assert!(contains(&pdf, "/AF["));
}

#[test]
fn every_relationship_is_written_in_pdf_a_3() {
    for relationship in ["Source", "Data", "Alternative", "Supplement", "Unspecified"] {
        let json = document(&format!(
            r#"{}"standards":["pdf-a-3b"],{}"#,
            meta(""),
            attachment(&format!(
                r#","mimeType":"text/xml","description":"Data","relationship":"{relationship}""#
            ))
        ));
        let pdf = render(&json, vec![xml()]).expect(relationship);
        assert!(
            contains(&pdf, &format!("/AFRelationship/{relationship}")),
            "{relationship}"
        );
    }
}

#[test]
fn pdf_a_3_attachments_default_to_the_creation_date_and_unspecified() {
    let json = document(&format!(
        r#"{}"standards":["pdf-a-3b"],{}"#,
        meta(""),
        attachment(r#","mimeType":"text/xml","description":"Data""#)
    ));
    let pdf = render(&json, vec![xml()]).expect("render");
    assert!(contains(&pdf, "/ModDate(D:20261201093000+01'00)"));
    assert!(contains(&pdf, "/AFRelationship/Unspecified"));
}

#[test]
fn attachments_without_a_standard_need_no_metadata_and_get_no_date() {
    let json = document(&attachment(""));
    let pdf = render(&json, vec![xml()]).expect("render");
    assert!(contains(&pdf, "/EmbeddedFiles"));
    assert!(contains(&pdf, "(factur-x.xml)"));
    // The engine never reads the clock, and PDF 1.7 has no associated files.
    assert!(!contains(&pdf, "/ModDate"));
    assert!(!contains(&pdf, "/AFRelationship"));
    let again = render(&json, vec![xml()]).expect("render");
    assert_eq!(pdf, again);
}

#[test]
fn factur_x_writes_its_descriptor_and_extension_schema() {
    let json = document(&format!(
        r#"{}"standards":["pdf-a-3b"],{}"facturX":{{"conformanceLevel":"EN 16931"}},"#,
        meta(""),
        attachment(FULL_ATTACHMENT)
    ));
    let pdf = render(&json, vec![xml()]).expect("render");
    assert!(contains(
        &pdf,
        "urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#"
    ));
    assert!(contains(&pdf, "<fx:DocumentType>INVOICE</fx:DocumentType>"));
    assert!(contains(
        &pdf,
        "<fx:DocumentFileName>factur-x.xml</fx:DocumentFileName>"
    ));
    assert!(contains(&pdf, "<fx:Version>1.0</fx:Version>"));
    assert!(contains(
        &pdf,
        "<fx:ConformanceLevel>EN 16931</fx:ConformanceLevel>"
    ));
    assert!(contains(&pdf, "Factur-X PDFA Extension Schema"));
    assert!(contains(&pdf, "<pdfaExtension:schemas>"));
}

#[test]
fn factur_x_takes_another_file_name() {
    let json = document(&format!(
        r#"{}"standards":["pdf-a-3u"],"attachments":[{{"asset":0,"name":"xrechnung.xml","mimeType":"text/xml","description":"XRechnung"}}],"facturX":{{"conformanceLevel":"XRECHNUNG","documentFileName":"xrechnung.xml"}},"#,
        meta("")
    ));
    let pdf = render(&json, vec![xml()]).expect("render");
    assert!(contains(
        &pdf,
        "<fx:DocumentFileName>xrechnung.xml</fx:DocumentFileName>"
    ));
    assert!(contains(
        &pdf,
        "<fx:ConformanceLevel>XRECHNUNG</fx:ConformanceLevel>"
    ));
}

#[test]
fn pdf_a_needs_a_creation_date() {
    let json = document(r#""meta":{"title":"Invoice"},"standards":["pdf-a-2b"],"#);
    let error = error(render(&json, Vec::new()));
    assert_error(&error, ErrorCode::StandardViolation, "meta.creationDate");
    assert!(error.message().contains("pdf-a-2b"), "{error}");
}

#[test]
fn pdf_a_refuses_letterheads() {
    let json = format!(
        r#"{{"v":1,{}"standards":["pdf-a-3b"],"pages":[{{}},{{"first":{{"letterhead":{{"asset":0}}}}}}]}}"#,
        meta("")
    );
    let error = error(render(&json, vec![fixture("pdf/letterhead.pdf")]));
    assert_error(
        &error,
        ErrorCode::StandardViolation,
        "pages[1].first.letterhead",
    );
}

#[test]
fn pdf_a_2_refuses_attachments() {
    for standard in ["pdf-a-2b", "pdf-a-2u"] {
        let json = document(&format!(
            r#"{}"standards":["{standard}"],{}"#,
            meta(""),
            attachment(FULL_ATTACHMENT)
        ));
        let error = error(render(&json, vec![xml()]));
        assert_error(&error, ErrorCode::StandardViolation, "attachments[0]");
    }
}

#[test]
fn pdf_a_3_needs_the_mime_type_and_description_of_attachments() {
    let missing_mime = document(&format!(
        r#"{}"standards":["pdf-a-3b"],{}"#,
        meta(""),
        attachment(r#","description":"Invoice""#)
    ));
    assert_error(
        &error(render(&missing_mime, vec![xml()])),
        ErrorCode::StandardViolation,
        "attachments[0].mimeType",
    );
    let missing_description = document(&format!(
        r#"{}"standards":["pdf-a-3b"],{}"#,
        meta(""),
        attachment(r#","mimeType":"text/xml""#)
    ));
    assert_error(
        &error(render(&missing_description, vec![xml()])),
        ErrorCode::StandardViolation,
        "attachments[0].description",
    );
}

#[test]
fn a_document_has_one_pdf_a_level() {
    let json = document(&format!(
        r#"{}"standards":["pdf-a-3b","pdf-a-2b"],"#,
        meta("")
    ));
    assert_error(
        &error(render(&json, Vec::new())),
        ErrorCode::InvalidDocument,
        "standards[1]",
    );
    let unknown = document(&format!(r#"{}"standards":["pdf-a-1b"],"#, meta("")));
    assert_eq!(
        error(render(&unknown, Vec::new())).code(),
        ErrorCode::InvalidDocument
    );
}

#[test]
fn factur_x_needs_pdf_a_3_and_its_attachment() {
    let without_standard = document(&format!(
        r#"{}{}"facturX":{{"conformanceLevel":"EN 16931"}},"#,
        meta(""),
        attachment(FULL_ATTACHMENT)
    ));
    assert_error(
        &error(render(&without_standard, vec![xml()])),
        ErrorCode::InvalidDocument,
        "facturX",
    );
    let other_name = document(&format!(
        r#"{}"standards":["pdf-a-3b"],{}"facturX":{{"conformanceLevel":"BASIC","documentFileName":"zugferd-invoice.xml"}},"#,
        meta(""),
        attachment(FULL_ATTACHMENT)
    ));
    assert_error(
        &error(render(&other_name, vec![xml()])),
        ErrorCode::InvalidDocument,
        "facturX.documentFileName",
    );
    let unknown_level = document(&format!(
        r#"{}"standards":["pdf-a-3b"],{}"facturX":{{"conformanceLevel":"COMFORT"}},"#,
        meta(""),
        attachment(FULL_ATTACHMENT)
    ));
    assert_eq!(
        error(render(&unknown_level, vec![xml()])).code(),
        ErrorCode::InvalidDocument
    );
}

#[test]
fn attachment_fields_are_validated() {
    let cases = [
        (
            attachment(r#","mimeType":"xml""#),
            "attachments[0].mimeType",
        ),
        (
            attachment(r#","modificationDate":"30.11.2026""#),
            "attachments[0].modificationDate",
        ),
        (
            r#""attachments":[{"asset":0,"name":""}],"#.to_owned(),
            "attachments[0].name",
        ),
        (
            r#""attachments":[{"asset":0,"name":"../factur-x.xml"}],"#.to_owned(),
            "attachments[0].name",
        ),
        // Names a viewer could save elsewhere or that disguise their type
        // (Phase 7 review): a Windows drive-relative path, the parent
        // directory, control characters and a right-to-left override.
        (
            r#""attachments":[{"asset":0,"name":"C:evil.exe"}],"#.to_owned(),
            "attachments[0].name",
        ),
        (
            r#""attachments":[{"asset":0,"name":".."}],"#.to_owned(),
            "attachments[0].name",
        ),
        (
            r#""attachments":[{"asset":0,"name":"a\u0000.xml"}],"#.to_owned(),
            "attachments[0].name",
        ),
        (
            r#""attachments":[{"asset":0,"name":"invoice\u202elmx.exe"}],"#.to_owned(),
            "attachments[0].name",
        ),
        (
            r#""attachments":[{"asset":0,"name":"a.xml","description":"a\u0001b"}],"#.to_owned(),
            "attachments[0].description",
        ),
        (
            r#""attachments":[{"asset":0,"name":"a.xml"},{"asset":1,"name":"a.xml"}],"#.to_owned(),
            "attachments[1].name",
        ),
        (
            r#""attachments":[{"asset":2,"name":"a.xml"}],"#.to_owned(),
            "attachments[0].asset",
        ),
        (
            r#""attachments":[{"asset":0,"name":"a.xml"},{"asset":0,"name":"b.xml"}],"#.to_owned(),
            "attachments[1].asset",
        ),
    ];
    for (fields, path) in cases {
        let json = document(&fields);
        let error = error(render(&json, vec![xml(), xml()]));
        assert_error(&error, ErrorCode::InvalidDocument, path);
    }
}

#[test]
fn metadata_cannot_break_out_of_the_xmp_packet() {
    // krilla writes the language into the XMP packet unescaped (Phase 7
    // review): a value with markup injected elements into the metadata.
    let injected =
        document(r#""meta":{"lang":"de</rdf:li><pdfaid:part>3</pdfaid:part><rdf:li>"},"#);
    let refused = error(render(&injected, vec![]));
    assert_error(&refused, ErrorCode::InvalidDocument, "meta.lang");
    // XML text cannot hold control characters.
    let control = document(r#""meta":{"title":"Invoice\u0007"},"#);
    assert_error(
        &error(render(&control, vec![])),
        ErrorCode::InvalidDocument,
        "meta.title",
    );
    let keywords = document(r#""meta":{"keywords":["a","b\u001b"]},"#);
    assert_error(
        &error(render(&keywords, vec![])),
        ErrorCode::InvalidDocument,
        "meta.keywords",
    );
    for lang in ["de", "de-DE", "zh-Hant-TW", "x-private", "sr-Latn-RS"] {
        let json = document(&format!(
            r#""meta":{{"lang":"{lang}","title":"Rechnung\n2026"}},"#
        ));
        render(&json, vec![]).unwrap_or_else(|error| panic!("{lang}: {error}"));
    }
}

#[test]
fn an_attachment_needs_a_buffer_no_node_uses() {
    let json = r#"{"v":1,"attachments":[{"asset":0,"name":"logo.png","mimeType":"image/png"}],"pages":[{"children":[{"t":"image","asset":0}]}]}"#;
    let error = error(render(json, vec![fixture("images/rgb.png")]));
    assert_error(&error, ErrorCode::InvalidDocument, "attachments[0].asset");
    assert!(error.message().contains("an image"), "{error}");
}

#[test]
fn characters_without_a_glyph_violate_pdf_a() {
    // Noto Sans has no Arabic letters: without a standard the engine draws
    // the empty glyph and warns; PDF/A forbids it.
    let json = format!(
        r#"{{"v":1,{}"standards":["pdf-a-3b"],"pages":[{{"children":[{{"t":"text","text":"مرحبا"}}]}}]}}"#,
        meta("")
    );
    let error = error(render(&json, Vec::new()));
    assert_eq!(error.code(), ErrorCode::StandardViolation, "{error}");
    assert!(error.message().contains("no registered font"), "{error}");
}

#[test]
fn images_svgs_links_and_outlines_render_in_pdf_a() {
    let json = format!(
        r#"{{"v":1,{}"standards":["pdf-a-3b"],"pages":[{{"children":[{{"t":"text","role":"h1","text":"Report"}},{{"t":"image","asset":0}},{{"t":"image","asset":1,"className":"opacity-50"}},{{"t":"svg","asset":2}},{{"t":"view","href":"https://example.com","children":[{{"t":"text","text":"Link"}}]}}]}}]}}"#,
        meta("")
    );
    let pdf = render(
        &json,
        vec![
            fixture("images/photo.jpg"),
            fixture("images/rgba.png"),
            fixture("images/chart.svg"),
        ],
    )
    .expect("render");
    assert!(contains(&pdf, "<pdfaid:part>3</pdfaid:part>"));
    assert!(contains(&pdf, "/Subtype/Link"));
    assert!(contains(&pdf, "/Outlines"));
}
