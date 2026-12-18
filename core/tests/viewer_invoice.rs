//! The invoice XML that the viewer finds in Factur-X and ZUGFeRD files.
#![allow(clippy::unwrap_used, reason = "the synthetic fixtures are valid")]

mod common;

use common::pdf::{flate_stream, pdf_of, stream};
use common::{fixture, render};
use rentnerpdf::viewer::{Document, Error, InvoiceFile};

const XML: &[u8] = b"<rsm:CrossIndustryInvoice/>";

/// A PDF whose catalog has these `entries`. `objects` start at number 4.
fn pdf_with(entries: &str, objects: Vec<Vec<u8>>) -> Vec<u8> {
    let mut all = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {entries} >>").into_bytes(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] >>".to_vec(),
    ];
    all.extend(objects);
    pdf_of(&all)
}

fn file(name: &str, object: u32) -> Vec<u8> {
    format!("<< /Type /Filespec /F ({name}) /EF << /F {object} 0 R >> >>").into_bytes()
}

fn names(list: &str) -> String {
    format!("/Names << /EmbeddedFiles << /Names [{list}] >> >>")
}

fn invoice(pdf: Vec<u8>) -> Result<Option<InvoiceFile>, Error> {
    Document::open(pdf).unwrap().invoice()
}

#[track_caller]
fn assert_invoice(pdf: Vec<u8>, name: &str, xml: &[u8]) {
    let found = invoice(pdf).unwrap().expect("an invoice");
    assert_eq!(found.name, name);
    assert!(found.xml == xml, "the XML of {name} differs");
}

#[test]
fn reads_the_invoice_that_the_engine_embeds_byte_for_byte() {
    let xml = fixture("zugferd/factur-x.xml");
    let json = r#"{"v":1,"standards":["pdf-a-3b"],"meta":{"title":"Invoice","creationDate":"2026-12-01T09:30:00+01:00"},"facturX":{"conformanceLevel":"EN 16931"},"attachments":[{"asset":1,"name":"terms.txt","mimeType":"text/plain","description":"Terms"},{"asset":0,"name":"factur-x.xml","mimeType":"text/xml","description":"Invoice"}],"pages":[{"children":[{"t":"text","text":"Invoice"}]}]}"#;
    let pdf = render(json, vec![xml.clone(), b"Terms".to_vec()]).unwrap();
    assert_invoice(pdf, "factur-x.xml", &xml);
}

#[test]
fn finds_every_standard_name_in_a_nested_name_tree() {
    for name in [
        "factur-x.xml",
        "xrechnung.xml",
        "zugferd-invoice.xml",
        "ZUGFeRD-invoice.xml",
    ] {
        let pdf = pdf_with(
            "/Names << /EmbeddedFiles 4 0 R >>",
            vec![
                b"<< /Kids [5 0 R] >>".to_vec(),
                // The node names itself as a child.
                b"<< /Kids [6 0 R 5 0 R] >>".to_vec(),
                b"<< /Names [(a) 7 0 R (b) 8 0 R] >>".to_vec(),
                file("data.xml", 9),
                file(name, 10),
                stream("", b"<data/>"),
                flate_stream("", XML),
            ],
        );
        assert_invoice(pdf, name, XML);
    }
}

#[test]
fn reads_a_file_that_only_the_document_refers_to() {
    let pdf = pdf_with(
        "/AF [4 0 R]",
        vec![
            b"<< /F (other.bin) /UF <FEFF0066006100630074007500720020002D0020007800320030002E0078006D006C> /EF << /UF 5 0 R >> >>".to_vec(),
            stream("", XML),
        ],
    );
    assert_invoice(pdf, "factur - x20.xml", XML);
}

#[test]
fn an_invoice_under_another_name_follows_the_standard_ones() {
    let files = vec![
        file("rechnung.XML", 6),
        file("factur-x.xml", 7),
        stream("", XML),
        stream("", b"<standard/>"),
    ];
    let both = pdf_with(&names("(a) 4 0 R (b) 5 0 R"), files.clone());
    assert_invoice(both, "factur-x.xml", b"<standard/>");
    let other = pdf_with(&names("(a) 4 0 R"), files);
    assert_invoice(other, "rechnung.XML", XML);
}

#[test]
fn other_files_are_no_invoice() {
    assert_eq!(invoice(pdf_with("", Vec::new())), Ok(None));
    let pdf = pdf_with(
        &names("(a) 4 0 R (b) 5 0 R (c) 99 0 R (d) 6 0 R"),
        vec![
            file("data.xml", 7),
            file("CrossIndustryInvoice.txt", 8),
            b"<< /F (factur-x.xml) >>".to_vec(),
            stream("", b"<data/>"),
            stream("", XML),
        ],
    );
    assert_eq!(invoice(pdf), Ok(None));
}

#[test]
fn damaged_data_keeps_the_name_of_the_file() {
    let pdf = pdf_with(
        &names("(a) 4 0 R"),
        vec![
            file("factur-x.xml", 5),
            stream("/Filter /FlateDecode", b"<invoice/>"),
        ],
    );
    assert_invoice(pdf, "factur-x.xml", b"");
}

#[test]
fn refuses_data_that_expands_beyond_the_limit() {
    let pdf = pdf_with(
        &names("(a) 4 0 R"),
        vec![
            file("factur-x.xml", 5),
            flate_stream("", &vec![b' '; 70 * 1024 * 1024]),
        ],
    );
    assert_eq!(invoice(pdf), Err(Error::Limit));
}
