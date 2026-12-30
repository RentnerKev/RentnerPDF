//! The invoice XML that the engine reads from Factur-X and ZUGFeRD files
//! (#375). The search is the viewer's (`tests/viewer_invoice.rs`); with the
//! `viewer` feature, both must give the same answer.
mod common;

use common::pdf::{flate_stream, pdf_of, stream};
use common::{engine, engine_options, fixture, render};
use rentnerpdf::{
    CancelToken, Engine, EngineOptions, Error, ErrorCode, InvoiceFile, InvoiceSearch, Limits,
};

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

/// A Factur-X invoice as the engine writes it, with a second attachment.
fn facturx(level: &str, file_name: &str, xml: &[u8]) -> Vec<u8> {
    let json = format!(
        r#"{{"v":1,"standards":["pdf-a-3b"],"meta":{{"title":"Invoice","creationDate":"2026-12-01T09:30:00+01:00"}},"facturX":{{"conformanceLevel":"{level}","documentFileName":"{file_name}"}},"attachments":[{{"asset":1,"name":"terms.txt","mimeType":"text/plain","description":"Terms"}},{{"asset":0,"name":"{file_name}","mimeType":"text/xml","description":"Invoice"}}],"pages":[{{"children":[{{"t":"text","text":"Invoice"}}]}}]}}"#
    );
    render(&json, vec![xml.to_vec(), b"Terms".to_vec()]).expect("a Factur-X invoice")
}

fn search(pdf: Vec<u8>) -> Result<Option<InvoiceFile>, Error> {
    let found = engine().invoice_file(InvoiceSearch::new(pdf.clone()));
    #[cfg(feature = "viewer")]
    assert_eq!(
        found.as_ref().ok(),
        rentnerpdf::viewer::Document::open(pdf)
            .and_then(|document| document.invoice())
            .as_ref()
            .ok(),
        "the engine and the viewer find another file"
    );
    found
}

#[track_caller]
fn assert_invoice(pdf: Vec<u8>, name: &str, xml: &[u8]) {
    let found = search(pdf).expect("a readable PDF").expect("an invoice");
    assert_eq!(found.name, name);
    assert!(found.xml == xml, "the XML of {name} differs");
}

#[track_caller]
fn assert_refused(engine: &Engine, pdf: &[u8], code: ErrorCode, message: &str) {
    let error = engine
        .invoice_file(InvoiceSearch::new(pdf.to_vec()))
        .expect_err("refused");
    assert_eq!(error.code(), code, "{error}");
    assert!(error.message().contains(message), "{error}");
}

#[test]
fn reads_the_invoices_that_the_engine_embeds_byte_for_byte() {
    let xml = fixture("zugferd/factur-x.xml");
    for (level, name) in [
        ("EN 16931", "factur-x.xml"),
        ("XRECHNUNG", "xrechnung.xml"),
        ("BASIC", "zugferd-invoice.xml"),
    ] {
        assert_invoice(facturx(level, name, &xml), name, &xml);
    }
}

#[test]
fn follows_name_trees_and_the_files_of_the_document() {
    let nested = pdf_with(
        "/Names << /EmbeddedFiles 4 0 R >>",
        vec![
            b"<< /Kids [5 0 R] >>".to_vec(),
            // The node names itself as a child.
            b"<< /Kids [6 0 R 5 0 R] >>".to_vec(),
            b"<< /Names [(a) 7 0 R (b) 8 0 R] >>".to_vec(),
            file("data.xml", 9),
            file("ORDER-X.xml", 10),
            stream("", b"<data/>"),
            flate_stream("", XML),
        ],
    );
    assert_invoice(nested, "ORDER-X.xml", XML);
    let associated = pdf_with(
        "/AF [4 0 R]",
        vec![
            b"<< /F (other.bin) /UF <FEFF0072006500630068006E0075006E0067002E0078006D006C> /EF << /UF 5 0 R >> >>".to_vec(),
            stream("", XML),
        ],
    );
    assert_invoice(associated, "rechnung.xml", XML);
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
fn other_pdfs_have_no_invoice() {
    let attachments = r#"{"v":1,"attachments":[{"asset":0,"name":"data.xml","mimeType":"text/xml"}],"pages":[{}]}"#;
    let pdfs = [
        fixture("pdf/letterhead.pdf"),
        fixture("pdf/letterhead-features.pdf"),
        fixture("pdf/viewer-form.pdf"),
        render(r#"{"v":1,"pages":[{},{}]}"#, Vec::new()).expect("a PDF"),
        render(attachments, vec![b"<data/>".to_vec()]).expect("a PDF"),
        pdf_with(
            &names("(a) 4 0 R (b) 5 0 R (c) 99 0 R (d) 6 0 R"),
            vec![
                file("data.xml", 7),
                file("CrossIndustryInvoice.txt", 8),
                b"<< /F (factur-x.xml) >>".to_vec(),
                stream("", b"<data/>"),
                stream("", XML),
            ],
        ),
    ];
    for (index, pdf) in pdfs.into_iter().enumerate() {
        assert_eq!(search(pdf), Ok(None), "PDF {index}");
    }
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
fn the_name_and_the_data_are_not_checked() {
    let files = |name: &str, data: &[u8]| {
        pdf_with(
            &names("(a) 4 0 R"),
            vec![file(name, 5), stream("/Filter /FlateDecode", data)],
        )
    };
    let xml: Vec<u8> = (0..500)
        .flat_map(|line| format!("<ram:LineTotalAmount>{}.00", line * 7919).into_bytes())
        .collect();
    let xml = [XML, &xml].concat();
    let data = rentnerpdf::deflate::encode_zlib(&xml);
    assert_invoice(
        files("../../rechnung.xml", &data),
        "../../rechnung.xml",
        &xml,
    );
    // Data with other bytes in the middle can still be decoded, although its
    // checksum is wrong. Data without its end cannot.
    let mut changed = data.clone();
    let middle = data.len() / 2;
    changed[middle..middle + 8].fill(0xFF);
    let found = search(files("factur-x.xml", &changed)).expect("a readable PDF");
    let found = found.expect("an invoice").xml;
    assert!(!found.is_empty() && found != xml);
    assert_invoice(files("factur-x.xml", &data[..middle]), "factur-x.xml", b"");
}

#[test]
fn refuses_files_it_cannot_read() {
    let engine = engine();
    let unsupported = ErrorCode::UnsupportedPdf;
    assert_refused(&engine, b"GIF89a", unsupported, "not a PDF");
    assert_refused(&engine, b"%PDF-1.7\n%%EOF", unsupported, "cannot be read");
    let source = pdf_with(
        &names("(a) 4 0 R"),
        vec![file("factur-x.xml", 5), stream("", XML)],
    );
    let encrypted = String::from_utf8_lossy(&source).replace(
        "/Root 1 0 R",
        "/Root 1 0 R/Encrypt<</Filter/Standard/V 1/R 2/O()/U()/P -44>>",
    );
    assert_refused(&engine, encrypted.as_bytes(), unsupported, "encrypted");
    let details = |pdf: &[u8]| {
        let error = engine
            .invoice_file(InvoiceSearch::new(pdf.to_vec()))
            .expect_err("refused");
        error
            .details()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(details(encrypted.as_bytes()), ["reason=encrypted"]);
    assert!(details(b"%PDF-1.7\n%%EOF").is_empty());
}

#[test]
fn the_engine_limits_apply() {
    let xml = vec![b' '; 4 * 1024 * 1024];
    let source = pdf_with(
        &names("(a) 4 0 R"),
        vec![file("factur-x.xml", 5), flate_stream("", &xml)],
    );
    let limited = |limits| {
        Engine::new(EngineOptions {
            limits,
            ..engine_options()
        })
        .expect("engine")
    };
    let small = limited(Limits {
        max_asset_bytes: 100,
        ..Limits::default()
    });
    let message = format!(
        "the PDF has {} bytes, the limit is 100 (maxAssetBytes)",
        source.len()
    );
    assert_refused(&small, &source, ErrorCode::LimitExceeded, &message);
    // The source is read, but the XML expands beyond the work allowed.
    let work = limited(Limits {
        max_letterhead_parse_bytes: 1024 * 1024,
        ..Limits::default()
    });
    assert_refused(
        &work,
        &source,
        ErrorCode::LimitExceeded,
        "reading the files of the PDF takes more work than the limit of 1048576 bytes (maxLetterheadParseBytes)",
    );
    let found = engine()
        .invoice_file(InvoiceSearch::new(source))
        .expect("within the defaults");
    assert_eq!(found.map(|file| file.xml.len()), Some(xml.len()));
}

#[test]
fn refuses_a_name_tree_beyond_its_depth() {
    let depth = 40;
    let mut nodes: Vec<Vec<u8>> = (0..depth)
        .map(|level| format!("<< /Kids [{} 0 R] >>", 5 + level).into_bytes())
        .collect();
    nodes.push(b"<< /Names [(a) 99 0 R] >>".to_vec());
    let pdf = pdf_with("/Names << /EmbeddedFiles 4 0 R >>", nodes);
    assert_refused(
        &engine(),
        &pdf,
        ErrorCode::LimitExceeded,
        "nested too deeply",
    );
}

#[test]
fn a_cancelled_search_stops() {
    let token = CancelToken::new();
    token.cancel();
    let search = InvoiceSearch::new(facturx("EN 16931", "factur-x.xml", XML));
    let error = engine()
        .invoice_file(search.with_cancel(token))
        .expect_err("cancelled");
    assert_eq!(error.code(), ErrorCode::Aborted);
}
