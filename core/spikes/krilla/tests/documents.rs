fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn facturx_invoice_embeds_xml_and_xmp_extension() {
    let pdf = krilla_spike::facturx_invoice().expect("invoice");
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(contains(&pdf, b"/AFRelationship/Alternative"));
    assert!(contains(&pdf, b"factur-x.xml"));
    assert!(contains(
        &pdf,
        b"urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#"
    ));
    assert!(contains(&pdf, b"<pdfaid:part>3</pdfaid:part>"));
    // JPEG data is embedded as DCT without re-encoding.
    assert!(contains(&pdf, b"/DCTDecode"));
}

#[test]
fn accessible_report_is_tagged() {
    let pdf = krilla_spike::accessible_report().expect("report");
    assert!(contains(&pdf, b"/StructTreeRoot"));
    assert!(contains(&pdf, b"/MarkInfo"));
    assert!(contains(&pdf, b"pdfuaid"));
}

#[test]
fn text_document_has_requested_page_count() {
    let pdf = krilla_spike::text_document(3).expect("pages");
    assert!(contains(&pdf, b"/Count 3"));
}
