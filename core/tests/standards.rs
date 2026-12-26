//! PDF/A output, attachments and the Factur-X descriptor (Phase 5),
//! checked in the PDF objects and the XMP metadata. veraPDF and Mustang
//! validate the output in CI (`.github/workflows/standards.yml`).
mod common;

use common::{assert_error, contains, fixture, page_count, render};
use rentnerpdf::ErrorCode;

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

fn xml() -> Vec<u8> {
    b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><invoice/>".to_vec()
}

fn error(result: Result<Vec<u8>, rentnerpdf::Error>) -> rentnerpdf::Error {
    result.expect_err("the render must fail")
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
fn factur_x_invoices_are_alternative_xml() {
    // Factur-X and ZUGFeRD allow the relationships Alternative, Data and
    // Source for the invoice XML and want an XML MIME type. Without a
    // relationship the invoice is an Alternative; other attachments stay
    // Unspecified.
    let invoice = |fields: &str| {
        document(&format!(
            r#"{}"standards":["pdf-a-3b"],"attachments":[{{"asset":0,"name":"factur-x.xml","description":"Invoice"{fields}}},{{"asset":1,"name":"notes.xml","mimeType":"text/xml","description":"Notes"}}],"facturX":{{"conformanceLevel":"EN 16931"}},"#,
            meta("")
        ))
    };
    let pdf = render(&invoice(r#","mimeType":"text/xml""#), vec![xml(), xml()]).expect("render");
    assert_eq!(pdf_matches(&pdf, "/AFRelationship/Alternative"), 1);
    assert_eq!(pdf_matches(&pdf, "/AFRelationship/Unspecified"), 1);
    for fields in [
        r#","mimeType":"application/xml","relationship":"Data""#,
        r#","mimeType":"Text/XML","relationship":"Source""#,
    ] {
        render(&invoice(fields), vec![xml(), xml()]).expect(fields);
    }
    for (fields, path) in [
        (
            r#","mimeType":"text/xml","relationship":"Supplement""#,
            "attachments[0].relationship",
        ),
        (
            r#","mimeType":"text/xml","relationship":"Unspecified""#,
            "attachments[0].relationship",
        ),
        (
            r#","mimeType":"application/octet-stream""#,
            "attachments[0].mimeType",
        ),
    ] {
        let error = error(render(&invoice(fields), vec![xml(), xml()]));
        assert_error(&error, ErrorCode::InvalidDocument, path);
    }
}

/// The number of times `needle` occurs in the PDF bytes.
fn pdf_matches(pdf: &[u8], needle: &str) -> usize {
    pdf.windows(needle.len())
        .filter(|window| *window == needle.as_bytes())
        .count()
}

/// With the `letterhead-redraw` feature (the native binding) letterheads
/// are drawn again for a standard (tests/letterhead_redraw.rs); without it
/// (the WebAssembly module) they are refused with their path, before
/// anything is written. Documents without a standard embed them either way.
#[test]
fn letterheads_in_standards_need_the_redraw() {
    let letter = |fields: &str| {
        format!(
            r#"{{"v":1,{fields}"pages":[{{"children":[{{"t":"text","text":"Dear customer"}}]}},{{"first":{{"letterhead":{{"asset":0}}}},"children":[{{"t":"text","text":"Page"}}]}}]}}"#
        )
    };
    let stationery = || vec![fixture("pdf/letterhead.pdf")];
    let plain = render(&letter(""), stationery()).expect("no standard");
    assert_eq!(page_count(&plain), 2);
    for standard in ["pdf-a-1b", "pdf-a-2u", "pdf-a-3b", "pdf-a-4f"] {
        let json = letter(&format!(r#"{}"standards":["{standard}"],"#, meta("")));
        let result = render(&json, stationery());
        if cfg!(feature = "letterhead-redraw") {
            let pdf = result.expect("redrawn");
            assert_eq!(page_count(&pdf), 2, "{standard}");
        } else {
            let failure = error(result);
            assert_error(
                &failure,
                ErrorCode::UnsupportedLetterhead,
                "pages[1].first.letterhead",
            );
            assert!(failure.message().starts_with(standard), "{failure}");
            assert!(failure.message().contains("native engine"), "{failure}");
        }
    }
}

#[test]
fn pdf_a_needs_a_creation_date() {
    let json = document(r#""meta":{"title":"Invoice"},"standards":["pdf-a-2b"],"#);
    let error = error(render(&json, Vec::new()));
    assert_error(&error, ErrorCode::StandardViolation, "meta.creationDate");
    assert!(error.message().contains("pdf-a-2b"), "{error}");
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
    let unknown = document(&format!(r#"{}"standards":["pdf-a-5b"],"#, meta("")));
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
        // The bidirectional marks ALM, LRM and RLM are format characters,
        // not control characters, but belong to the same Bidi_Control set.
        (
            r#""attachments":[{"asset":0,"name":"invoice\u061c.xml"}],"#.to_owned(),
            "attachments[0].name",
        ),
        (
            r#""attachments":[{"asset":0,"name":"invoice\u200e.xml"}],"#.to_owned(),
            "attachments[0].name",
        ),
        (
            r#""attachments":[{"asset":0,"name":"invoice\u200f.xml"}],"#.to_owned(),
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
    // The language goes into the XMP packet unescaped (Phase 7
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

#[test]
fn every_pdf_a_level_writes_its_part_conformance_and_version() {
    // PDF/A-4 has no conformance letter of its own; `f` and `e` are written
    // as F and E. The accessible levels need the language.
    for (standard, part, conformance, version) in [
        ("pdf-a-1a", "1", Some("A"), "%PDF-1.4"),
        ("pdf-a-1b", "1", Some("B"), "%PDF-1.4"),
        ("pdf-a-2a", "2", Some("A"), "%PDF-1.7"),
        ("pdf-a-3a", "3", Some("A"), "%PDF-1.7"),
        ("pdf-a-4", "4", None, "%PDF-2.0"),
        ("pdf-a-4f", "4", Some("F"), "%PDF-2.0"),
        ("pdf-a-4e", "4", Some("E"), "%PDF-2.0"),
    ] {
        let json = document(&format!(
            r#"{}"standards":["{standard}"],"#,
            meta(r#","lang":"en""#)
        ));
        let pdf = render(&json, Vec::new()).unwrap_or_else(|error| panic!("{standard}: {error}"));
        assert!(pdf.starts_with(version.as_bytes()), "{standard}: version");
        assert!(
            contains(&pdf, &format!("<pdfaid:part>{part}</pdfaid:part>")),
            "{standard}: part"
        );
        match conformance {
            Some(level) => assert!(
                contains(
                    &pdf,
                    &format!("<pdfaid:conformance>{level}</pdfaid:conformance>")
                ),
                "{standard}: conformance"
            ),
            None => assert!(!contains(&pdf, "<pdfaid:conformance>"), "{standard}"),
        }
        let tagged = standard.ends_with('a');
        assert_eq!(
            contains(&pdf, "/StructTreeRoot"),
            tagged,
            "{standard}: structure tree"
        );
    }
}

#[test]
fn accessible_pdf_a_levels_need_the_language_and_alt_text() {
    for standard in ["pdf-a-1a", "pdf-a-2a", "pdf-a-3a"] {
        let json = document(&format!(r#"{}"standards":["{standard}"],"#, meta("")));
        let failure = error(render(&json, Vec::new()));
        assert_error(&failure, ErrorCode::StandardViolation, "meta.lang");
        assert!(failure.message().contains(standard), "{failure}");
        let image = format!(
            r#"{{"v":1,{}"standards":["{standard}"],"pages":[{{"children":[{{"t":"image","asset":0}}]}}]}}"#,
            meta(r#","lang":"en""#)
        );
        let failure = error(render(&image, vec![fixture("images/photo.jpg")]));
        assert_error(
            &failure,
            ErrorCode::StandardViolation,
            "pages[0].children[0]",
        );
        assert!(
            failure
                .message()
                .contains(&format!("{standard} needs alt text")),
            "{failure}"
        );
    }
    // Unlike PDF/UA-1, they need no title.
    let untitled = document(&format!(
        r#""meta":{{"lang":"en",{DATE}}},"standards":["pdf-a-3a"],"#
    ));
    render(&untitled, Vec::new()).expect("pdf-a-3a without a title");
}

#[test]
fn pdf_a_1_and_pdf_a_4_refuse_attachments() {
    for (standard, hint) in [
        ("pdf-a-1b", "pdf-a-3b"),
        ("pdf-a-1a", "pdf-a-3b"),
        ("pdf-a-4", "pdf-a-4f"),
    ] {
        let json = document(&format!(
            r#"{}"standards":["{standard}"],{}"#,
            meta(r#","lang":"en""#),
            attachment(FULL_ATTACHMENT)
        ));
        let error = error(render(&json, vec![xml()]));
        assert_error(&error, ErrorCode::StandardViolation, "attachments[0]");
        assert!(error.message().contains(hint), "{standard}: {error}");
    }
}

#[test]
fn pdf_a_4f_and_pdf_a_4e_take_attachments_as_associated_files() {
    for standard in ["pdf-a-4f", "pdf-a-4e"] {
        let json = document(&format!(
            r#"{}"standards":["{standard}"],{}"#,
            meta(""),
            attachment(FULL_ATTACHMENT)
        ));
        let pdf = render(&json, vec![xml()]).unwrap_or_else(|error| panic!("{standard}: {error}"));
        assert!(contains(&pdf, "(factur-x.xml)"), "{standard}");
        assert!(contains(&pdf, "/AFRelationship/Alternative"), "{standard}");
        assert!(contains(&pdf, "/ModDate"), "{standard}: date");
    }
}

#[test]
fn pdf_ua_1_needs_pdf_1_7() {
    for (standard, version) in [("pdf-a-1b", "PDF 1.4"), ("pdf-a-4", "PDF 2.0")] {
        let json = document(&format!(
            r#"{}"standards":["{standard}","pdf-ua-1"],"#,
            meta(r#","lang":"en""#)
        ));
        let error = error(render(&json, Vec::new()));
        assert_error(&error, ErrorCode::InvalidDocument, "standards[1]");
        assert!(error.message().contains(version), "{error}");
    }
    for standard in ["pdf-a-2a", "pdf-a-3u"] {
        let json = document(&format!(
            r#"{}"standards":["pdf-ua-1","{standard}"],"#,
            meta(r#","lang":"en""#)
        ));
        let pdf = render(&json, Vec::new()).unwrap_or_else(|error| panic!("{standard}: {error}"));
        assert!(
            contains(&pdf, "<pdfuaid:part>1</pdfuaid:part>"),
            "{standard}"
        );
    }
}

#[test]
fn pdf_a_1_refuses_transparency() {
    let with = |standard: &str, class: &str| {
        let json = format!(
            r#"{{"v":1,{}"standards":["{standard}"],"pages":[{{"children":[{{"t":"view","className":"h-10 w-10 {class}"}}]}}]}}"#,
            meta("")
        );
        render(&json, Vec::new())
    };
    for class in [
        "bg-red-500/50",
        "bg-red-500 opacity-50",
        "bg-red-500 opacity-0",
        "bg-linear-to-r from-red-500 to-transparent",
        "bg-conic from-red-500 to-red-500/50",
        "bg-red-500 shadow-md",
        "bg-red-500 shadow-[0_2px_8px_black]",
        "bg-red-500 inset-shadow-xs",
        "bg-red-500 ring-2 ring-red-500/50",
    ] {
        let error = error(with("pdf-a-1b", class));
        assert_eq!(error.code(), ErrorCode::StandardViolation, "{error}");
        assert!(error.message().contains("PDF/A-1"), "{error}");
        with("pdf-a-2b", class).expect(class);
    }
    for class in [
        "bg-red-500",
        "bg-red-500 opacity-100",
        "bg-linear-to-r from-red-500 to-blue-500",
        "bg-radial from-red-500 to-blue-500",
        "bg-conic from-red-500 to-blue-500",
        "bg-red-500 shadow-none",
        "bg-red-500 shadow-[4px_4px_black]",
        "bg-red-500 ring-2 inset-ring ring-offset-2 ring-blue-500",
    ] {
        with("pdf-a-1b", class).expect(class);
    }
}

#[test]
fn factur_x_needs_pdf_a_3_not_pdf_a_4() {
    let json = document(&format!(
        r#"{}"standards":["pdf-a-4f"],{}"facturX":{{"conformanceLevel":"EN 16931"}},"#,
        meta(""),
        attachment(FULL_ATTACHMENT)
    ));
    let error = error(render(&json, vec![xml()]));
    assert_error(&error, ErrorCode::InvalidDocument, "facturX");
    assert!(error.message().contains("pdf-a-3a"), "{error}");
    let accessible = document(&format!(
        r#"{}"standards":["pdf-a-3a"],"facturX":{{"conformanceLevel":"XRECHNUNG","documentFileName":"xrechnung.xml"}},"attachments":[{{"asset":0,"name":"xrechnung.xml"{FULL_ATTACHMENT}}}],"#,
        meta(r#","lang":"de""#),
    ));
    let pdf = render(&accessible, vec![xml()]).expect("pdf-a-3a invoice");
    assert!(contains(
        &pdf,
        "<fx:ConformanceLevel>XRECHNUNG</fx:ConformanceLevel>"
    ));
    assert!(contains(
        &pdf,
        "<fx:DocumentFileName>xrechnung.xml</fx:DocumentFileName>"
    ));
}
