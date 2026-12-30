#![allow(
    clippy::unwrap_used,
    reason = "the synthetic fixtures and expected pixels are valid"
)]

use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};

use rentnerpdf::viewer::{Document, Error, FieldType, Frame, LayoutDocument, LinkDestination};

#[path = "viewer/backgrounds.rs"]
mod backgrounds;
#[path = "viewer/colors.rs"]
mod colors;
#[path = "viewer/columns.rs"]
mod columns;
#[path = "viewer/font_text.rs"]
mod font_text;
#[path = "viewer/form_fields.rs"]
mod form_fields;
#[path = "viewer/gradients.rs"]
mod gradients;
#[path = "viewer/initial_view.rs"]
mod initial_view;
#[path = "viewer/meshes.rs"]
mod meshes;
#[path = "viewer/opacity.rs"]
mod opacity;
#[path = "viewer/operators.rs"]
mod operators;
#[path = "viewer/paint.rs"]
mod paint;
#[path = "common/raster.rs"]
mod raster;
#[path = "viewer/shadows.rs"]
mod shadows;
#[path = "viewer/transforms.rs"]
mod transforms;

fn make_pdf(pages: usize, page_box: &str, content: &str) -> Vec<u8> {
    make_pdf_with_objects(pages, page_box, content, &[])
}

fn make_pdf_with_objects(
    pages: usize,
    page_box: &str,
    content: &str,
    resources: &[&str],
) -> Vec<u8> {
    make_pdf_with_catalog(pages, page_box, content, resources, "")
}

fn make_pdf_with_catalog(
    pages: usize,
    page_box: &str,
    content: &str,
    resources: &[&str],
    catalog: &str,
) -> Vec<u8> {
    let mut pdf = String::from("%PDF-1.7\n");
    let mut offsets = vec![0];
    let mut object = |id, data: &str| {
        offsets.push(pdf.len());
        writeln!(pdf, "{id} 0 obj\n{data}\nendobj").unwrap();
    };
    object(1, &format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"));
    let kids: String = (0..pages)
        .map(|page| format!("{} 0 R ", page + 4))
        .collect();
    object(
        2,
        &format!("<< /Type /Pages /Kids [ {kids}] /Count {pages} >>"),
    );
    object(
        3,
        &format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    );
    for page in 0..pages {
        object(
            page + 4,
            &format!("<< /Type /Page /Parent 2 0 R {page_box} /Contents 3 0 R >>"),
        );
    }
    for (index, resource) in resources.iter().enumerate() {
        object(pages + 4 + index, resource);
    }
    let xref = pdf.len();
    writeln!(pdf, "xref\n0 {}\n0000000000 65535 f ", offsets.len()).unwrap();
    for offset in &offsets[1..] {
        writeln!(pdf, "{offset:010} 00000 n ").unwrap();
    }
    writeln!(
        pdf,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
        offsets.len()
    )
    .unwrap();
    pdf.into_bytes()
}

#[test]
fn pdf_outline_resolves_explicit_and_named_children() {
    let pdf = Document::open(make_pdf_with_catalog(
        2,
        "/MediaBox [0 0 200 100]",
        "",
        &[
            "<< /Type /Outlines /First 7 0 R /Last 9 0 R >>",
            "<< /Title (Part one) /Dest [4 0 R /Fit] /First 8 0 R /Next 9 0 R >>",
            "<< /Title <FEFF00DC006200650072> /A << /S /GoTo /D (chapter) >> >>",
            "<< /Title (Part two) /A << /S /URI /URI (https://example.test/) >> >>",
            "<< /Names [(chapter) [5 0 R /XYZ 0 70 null]] >>",
        ],
        "/Outlines 6 0 R /Names << /Dests 10 0 R >>",
    ))
    .unwrap();
    let outline: serde_json::Value = serde_json::from_slice(&pdf.outline_json().unwrap()).unwrap();
    assert_eq!(
        outline,
        serde_json::json!([
            {"title":"Part one", "page":0, "children":[
                {"title":"Über", "page":1, "left":0, "top":30, "children":[]}
            ]},
            {"title":"Part two", "children":[]}
        ])
    );
}

#[test]
fn layout_outline_retains_hierarchy_and_physical_pages() {
    let json = br#"{"v":1,"pages":[
        {"children":[{"t":"text","text":"Part","role":"h1"}]},
        {"className":"pt-[16pt]","children":[{"t":"text","text":"Topic","role":"h2"}]}
    ]}"#;
    let fonts = vec![include_bytes!("../../web/src/fonts/NotoSans-Regular.ttf").to_vec()];
    let doc = LayoutDocument::open(json.to_vec(), fonts, vec![]).unwrap();
    let outline: serde_json::Value = serde_json::from_slice(&doc.outline_json().unwrap()).unwrap();
    assert_eq!(outline[0]["title"], "Part");
    assert_eq!(outline[0]["page"], 0);
    assert_eq!(outline[0]["children"][0]["title"], "Topic");
    assert_eq!(outline[0]["children"][0]["page"], 1);
    assert_eq!(outline[0]["children"][0]["top"], 16);
}

#[test]
fn pdf_fit_rect_destination_uses_the_displayed_corner_after_rotation() {
    for (rotation, left, top) in [
        (0, 20.0, 60.0),
        (90, 10.0, 20.0),
        (180, 120.0, 10.0),
        (270, 60.0, 120.0),
    ] {
        let pdf = Document::open(make_pdf(
            1,
            &format!(
                "/MediaBox [0 0 220 120] /CropBox [10 10 210 110] /Rotate {rotation} \
                 /Annots [<< /Subtype /Link /Rect [20 20 40 40] \
                 /Dest [4 0 R /FitR 30 20 90 50] >>]"
            ),
            "",
        ))
        .unwrap();
        let content = pdf.page_content(0).unwrap();
        let LinkDestination::Page {
            index,
            left: x,
            top: y,
        } = content.links[0].destination
        else {
            panic!("expected a page destination");
        };
        assert_eq!(index, 0);
        assert_eq!((x, y), (Some(left), Some(top)), "rotation {rotation}");
    }
}

#[test]
fn user_unit_scales_the_rotated_crop_raster_widgets_and_destinations_together() {
    let pdf = Document::open(make_pdf_with_catalog(
        1,
        "/MediaBox [0 0 240 200] /CropBox [10 10 210 110] /Rotate 90 /UserUnit 2 \
         /Annots [5 0 R << /Subtype /Link /Rect [20 30 40 60] \
         /Dest [4 0 R /XYZ null 80 null] >>]",
        "1 0 0 rg 20 30 20 30 re f",
        &["<< /Subtype /Widget /FT /Tx /T (name) /Rect [20 30 40 60] >>"],
        "/AcroForm << /Fields [5 0 R] >>",
    ))
    .unwrap();
    assert_eq!(pdf.page_size(0), Some((200.0, 400.0)));
    let frame = pdf.render_page(0, 1.0, None).unwrap();
    assert_eq!((frame.width(), frame.height()), (200, 400));
    assert_eq!(pixel(&frame, 90, 50), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, 101, 50), [255; 4]);
    let content = pdf.page_content(0).unwrap();
    let rect = content.links[0].rect;
    assert_eq!(
        (rect.x0, rect.y0, rect.x1, rect.y1),
        (40.0, 20.0, 100.0, 60.0)
    );
    assert_eq!(content.fields[0].rect, rect);
    assert!(matches!(
        content.links[0].destination,
        LinkDestination::Page {
            index: 0,
            left: Some(140.0),
            top: None
        }
    ));
}

#[test]
fn user_unit_accepts_fractional_points_and_keeps_raster_limits() {
    for (unit, size) in [
        ("0.5", (120.0, 100.0)),
        ("2", (480.0, 400.0)),
        ("-1", (240.0, 200.0)),
    ] {
        let page = format!("/MediaBox [0 0 240 200] /UserUnit {unit}");
        let pdf = Document::open(make_pdf(1, &page, "")).unwrap();
        assert_eq!(pdf.page_size(0), Some(size));
    }
    let large = Document::open(make_pdf(1, "/MediaBox [0 0 240 200] /UserUnit 75000", "")).unwrap();
    assert!(matches!(large.render_page(0, 1.0, None), Err(Error::Limit)));
}

#[test]
fn pdf_relative_web_links_use_the_catalog_base_and_still_filter_schemes() {
    let actions = [
        "chapter.html",
        "../intro#top",
        "/index?x=../two",
        "?v=2",
        "#heading",
        "//cdn.example.test/logo",
        "https://other.example.test/",
        "javascript:alert",
        "file:///tmp/document.pdf",
        "data:text/html,test",
    ];
    let annotations = actions
        .iter()
        .map(|href| {
            format!("<< /Subtype /Link /Rect [10 10 20 20] /A << /S /URI /URI ({href}) >> >>")
        })
        .collect::<String>();
    let page = format!("/MediaBox [0 0 100 100] /Annots [{annotations}]");
    let links = |catalog| {
        let pdf = Document::open(make_pdf_with_catalog(1, &page, "", &[], catalog)).unwrap();
        pdf.page_content(0)
            .unwrap()
            .links
            .into_iter()
            .map(|link| {
                let LinkDestination::Uri(href) = link.destination else {
                    panic!("expected a URI");
                };
                href.to_string()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        links("/URI << /Base (https://example.test/guide/start.pdf?v=1#old) >>"),
        [
            "https://example.test/guide/chapter.html",
            "https://example.test/intro#top",
            "https://example.test/index?x=../two",
            "https://example.test/guide/start.pdf?v=2",
            "https://example.test/guide/start.pdf?v=1#heading",
            "https://cdn.example.test/logo",
            "https://other.example.test/",
        ]
    );
    for catalog in [
        "",
        "/URI << /Base (file:///tmp/) >>",
        "/URI << /Base (https://) >>",
    ] {
        assert_eq!(links(catalog), ["https://other.example.test/"]);
    }
}

#[test]
fn multiline_appearances_wrap_at_the_selected_fonts_actual_advance() {
    let document = Document::open(make_pdf_with_catalog(
        1,
        "/MediaBox [0 0 240 200] /Annots [5 0 R]",
        "",
        &["<< /Subtype /Widget /FT /Tx /Ff 4096 /T (notes) /Rect [20 110 140 175] >>"],
        "/AcroForm << /Fields [5 0 R] >>",
    ))
    .unwrap();
    for value in ["WWWWWWWWWWWWWW", "ШШШШШШШШШШШШШШ"] {
        let filled = document
            .filled_pdf(&form_updates(&[("notes", value)]))
            .unwrap();
        let pdf = Document::open(filled).unwrap();
        let content = pdf.page_content(0).unwrap();
        assert_eq!(content.text.len(), 2);
        assert!(content.text.iter().all(|line| line.rect.x1 <= 140.0));
        assert_eq!(
            content
                .text
                .iter()
                .map(|line| line.text.as_str())
                .collect::<String>(),
            value
        );
    }
}

fn acroform() -> Vec<u8> {
    make_pdf_with_catalog(
        1,
        "/MediaBox [0 0 240 200] /Annots [6 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R 13 0 R]",
        "",
        &[
            "<< /FT /Tx /T (contact) /Parent 14 0 R /TU (Full name) /V (Before) /MaxLen 24 /Kids [6 0 R] >>",
            "<< /Subtype /Widget /Parent 5 0 R /Rect [20 160 170 184] >>",
            "<< /FT /Btn /Ff 49152 /T (method) /V /A /Kids [8 0 R 9 0 R] >>",
            "<< /Subtype /Widget /Parent 7 0 R /Rect [20 130 40 150] /AS /A /AP << /N << /Off 15 0 R /A 15 0 R >> >> >>",
            "<< /Subtype /Widget /Parent 7 0 R /Rect [60 130 80 150] /AS /Off /AP << /N << /Off 15 0 R /B 15 0 R >> >> >>",
            "<< /Subtype /Widget /FT /Ch /T (choice) /V (Alpha) /Ff 131072 /Rect [20 100 130 120] /Opt [(Alpha) [(beta) (Beta)]] >>",
            "<< /Subtype /Widget /FT /Tx /T (password) /V (fixed) /Ff 8192 /Rect [20 70 130 90] >>",
            "<< /Subtype /Widget /FT /Btn /T (check) /V /Off /AS /Off /Rect [20 50 40 68] >>",
            "<< /Subtype /Widget /FT /Tx /T (readOnly) /V (Fixed) /Ff 1 /Rect [20 20 130 42] >>",
            "<< /T (customer) /Kids [5 0 R] >>",
            "<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Length 0 >>\nstream\n\nendstream",
        ],
        "/AcroForm << /Fields [14 0 R 7 0 R 10 0 R 11 0 R 12 0 R 13 0 R] >>",
    )
}

fn form_updates(fields: &[(&str, &str)]) -> Vec<u8> {
    let mut buffer = Vec::new();
    for (name, value) in fields {
        for item in [name, value] {
            buffer.extend((item.len() as u32).to_le_bytes());
            buffer.extend(item.as_bytes());
        }
    }
    buffer
}

#[test]
fn acroform_round_trips_values_widget_states_and_print_appearances() {
    let source = acroform();
    let pdf = Document::open(source.clone()).unwrap();
    let content = pdf.page_content(0).unwrap();
    let field = &content.fields[0];
    assert_eq!(field.name, "customer.contact");
    assert_eq!(field.label.as_deref(), Some("Full name"));
    assert_eq!(field.max_length, Some(24));
    assert_eq!(field.rect.y0, 16.0);
    assert_eq!(content.fields[1].field_type, FieldType::Radio);
    assert!(content.fields[1].no_toggle_to_off);
    assert_eq!(content.fields[2].export_value.as_deref(), Some("B"));
    assert_eq!(content.fields[3].options[1].label, "Beta");
    assert!(content.fields[4].password && !content.fields[4].read_only);
    assert!(content.fields[4].value.is_empty());
    assert!(content.fields[6].read_only);
    for edit in [
        ("readOnly", "different"),
        ("method", ""),
        ("choice", "unknown"),
        ("customer.contact", "two\nlines"),
    ] {
        assert!(matches!(
            pdf.filled_pdf(&form_updates(&[edit])),
            Err(Error::UnsupportedContent)
        ));
    }
    assert!(pdf.filled_pdf(&[0, 0, 0]).is_err());
    let filled = pdf
        .filled_pdf(&form_updates(&[
            ("customer.contact", "Zoë"),
            ("method", "B"),
            ("choice", "beta"),
            ("check", "Yes"),
        ]))
        .unwrap();
    assert!(filled.starts_with(&source));
    let reopened = Document::open(filled.clone()).unwrap();
    let content = reopened.page_content(0).unwrap();
    assert_eq!(
        content
            .fields
            .iter()
            .map(|field| field.value.as_str())
            .collect::<Vec<_>>(),
        ["Zoë", "B", "B", "beta", "", "Yes", "Fixed"]
    );
    assert!(
        content
            .text
            .iter()
            .any(|region| region.text.contains("Zoë"))
    );
    assert!(
        content
            .text
            .iter()
            .any(|region| region.text.contains("Beta"))
    );
    let raw = rentnerpdf::pdf::syntax::Pdf::new(filled).unwrap();
    use rentnerpdf::pdf::syntax::object::{Dict, ObjRef};
    for (id, state) in [(8, &b"Off"[..]), (9, &b"B"[..]), (12, &b"Yes"[..])] {
        let widget = raw
            .xref()
            .get::<Dict>(ObjRef {
                obj_number: id,
                generation: 0,
            })
            .unwrap();
        assert_eq!(widget.get::<Vec<u8>>(b"AS").as_deref(), Some(state));
        assert_eq!(widget.get::<i32>(b"F"), Some(4));
    }
    let twice = reopened
        .filled_pdf(&form_updates(&[("check", "")]))
        .unwrap();
    let twice = Document::open(twice).unwrap();
    assert_eq!(twice.page_content(0).unwrap().fields[5].value, "");
}

#[test]
fn acroform_embeds_unicode_text_and_reports_missing_form_glyphs() {
    let document = Document::open(acroform()).unwrap();
    let value = "Łukasz Γ";
    let filled = document
        .filled_pdf(&form_updates(&[("customer.contact", value)]))
        .unwrap();
    let reopened = Document::open(filled).unwrap();
    let content = reopened.page_content(0).unwrap();
    assert_eq!(content.fields[0].value, value);
    assert!(content.text.iter().any(|run| run.text == value));
    let frame = reopened.render_page(0, 1.0, None).unwrap();
    assert!((22..110).any(|x| (21..34).any(|y| pixel(&frame, x, y)[0] < 64)));
    assert!(matches!(
        document.filled_pdf(&form_updates(&[("customer.contact", "🦄")])),
        Err(Error::MissingFormGlyph)
    ));
}

#[test]
fn acroform_reuses_the_input_documents_embedded_cjk_glyphs() {
    use rentnerpdf::{Engine, EngineOptions};

    let engine = Engine::new(EngineOptions {
        default_fonts: vec![
            include_bytes!("../../fixtures/fonts/NotoSansCJKjp-Subset.otf").to_vec(),
        ],
        ..EngineOptions::default()
    })
    .unwrap();
    let input = r#"{
        "v":1,
        "pages":[{"size":{"width":240,"height":200},"children":[{"t":"text","text":"漢字"}]}],
        "formFields":[{"type":"text","name":"name","label":"Name","page":1,
                       "rect":{"x":20,"y":110,"width":150,"height":24}}]
    }"#;
    let source = engine.render(input.as_bytes()).unwrap();
    let document = Document::open(source).unwrap();
    assert!(
        document
            .page_content(0)
            .unwrap()
            .text
            .iter()
            .any(|run| run.text == "漢字")
    );
    let filled = document
        .filled_pdf(&form_updates(&[("name", "字漢")]))
        .unwrap();
    let reopened = Document::open(filled).unwrap();
    let content = reopened.page_content(0).unwrap();
    assert_eq!(content.fields[0].value, "字漢");
    assert!(content.text.iter().any(|run| run.text == "字漢"));
    let frame = reopened.render_page(0, 1.0, None).unwrap();
    assert!((24..47).any(|x| (114..130).any(|y| pixel(&frame, x, y)[0] < 64)));
}

#[test]
fn acroform_reuses_cjk_glyphs_only_embedded_in_the_existing_appearance() {
    use rentnerpdf::pdf::syntax::object::{Array, Dict, Stream};
    use rentnerpdf::pdf::syntax::{Pdf, import_resources};
    use rentnerpdf::{Engine, EngineOptions};

    let engine = Engine::new(EngineOptions {
        default_fonts: vec![
            include_bytes!("../../fixtures/fonts/NotoSansCJKjp-Subset.otf").to_vec(),
        ],
        ..EngineOptions::default()
    })
    .unwrap();
    let input = r#"{
        "v":1,
        "pages":[{"size":{"width":240,"height":200}}],
        "formFields":[{"type":"text","name":"name","label":"Name","page":1,"value":"漢字",
                       "rect":{"x":20,"y":110,"width":150,"height":24}}]
    }"#;
    let source = engine.render(input.as_bytes()).unwrap();
    let parsed = Pdf::new(source.clone()).unwrap();
    let page = &parsed.pages()[0];
    assert!(import_resources(page).all(|(name, fonts)| name != b"Font" || fonts.is_empty()));
    let root = parsed.xref().get::<Dict>(parsed.xref().root()).unwrap();
    let defaults = root
        .get::<Dict>(b"AcroForm")
        .and_then(|form| form.get::<Dict>(b"DR"))
        .and_then(|resources| resources.get::<Dict>(b"Font"));
    let has_cid_font = |fonts: &Dict| {
        fonts.keys().any(|key| {
            fonts
                .get::<Dict>(key)
                .is_some_and(|font| font.name_eq(b"Subtype", b"Type0"))
        })
    };
    assert!(!defaults.as_ref().is_some_and(has_cid_font));
    let widget = page
        .raw()
        .get::<Array>(b"Annots")
        .unwrap()
        .iter::<Dict>()
        .next()
        .unwrap();
    let normal = widget
        .get::<Dict>(b"AP")
        .unwrap()
        .get::<Stream>(b"N")
        .unwrap();
    let fonts = normal
        .dict()
        .get::<Dict>(b"Resources")
        .unwrap()
        .get::<Dict>(b"Font")
        .unwrap();
    assert!(has_cid_font(&fonts));

    let filled = Document::open(source)
        .unwrap()
        .filled_pdf(&form_updates(&[("name", "字漢")]))
        .unwrap();
    let reopened = Document::open(filled).unwrap();
    let content = reopened.page_content(0).unwrap();
    assert_eq!(content.fields[0].value, "字漢");
    assert!(content.text.iter().any(|run| run.text == "字漢"));
}

#[test]
fn acroform_updates_a_source_with_a_cross_reference_stream() {
    let classic = acroform();
    let offset = classic
        .windows(6)
        .position(|bytes| bytes == b"\nxref\n")
        .unwrap()
        + 1;
    let table = std::str::from_utf8(&classic[offset..]).unwrap();
    let mut lines = table.lines().skip(1);
    let count = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let mut xref = Vec::new();
    for line in lines.take(count) {
        let mut columns = line.split_whitespace();
        let position = columns.next().unwrap().parse::<u32>().unwrap();
        let generation = columns.next().unwrap().parse::<u16>().unwrap();
        xref.push(u8::from(columns.next() == Some("n")));
        xref.extend(position.to_be_bytes());
        xref.extend(generation.to_be_bytes());
    }
    xref.push(1);
    xref.extend((offset as u32).to_be_bytes());
    xref.extend([0, 0]);
    let mut source = classic[..offset].to_vec();
    source.extend(
        format!(
            "{count} 0 obj\n<< /Type /XRef /Size {} /Root 1 0 R /W [1 4 2] /Length {} >>\nstream\n",
            count + 1,
            xref.len(),
        )
        .as_bytes(),
    );
    source.extend(xref);
    source.extend(format!("\nendstream\nendobj\nstartxref\n{offset}\n%%EOF\n").as_bytes());

    let source_len = source.len();
    let pdf = Document::open(source).unwrap();
    let filled = pdf
        .filled_pdf(&form_updates(&[("customer.contact", "Updated")]))
        .unwrap();
    let appended = &filled[source_len..];
    assert!(
        appended.windows(11).any(|window| window == b"/Type /XRef"),
        "incremental update on an XRef-stream PDF must write an XRef stream"
    );
    assert!(
        !appended.windows(6).any(|window| window == b"\nxref\n"),
        "must not append a classic xref table to an XRef-stream PDF"
    );
    let reopened = Document::open(filled).unwrap();
    assert_eq!(reopened.page_content(0).unwrap().fields[0].value, "Updated");
    let twice = reopened
        .filled_pdf(&form_updates(&[("customer.contact", "Second")]))
        .unwrap();
    let reopened = Document::open(twice).unwrap();
    assert_eq!(reopened.page_content(0).unwrap().fields[0].value, "Second");
}

#[test]
fn pdf_content_maps_unicode_standard_font_spacing_and_actual_text_without_outlines() {
    let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap\n\
        /CMapType 2 def /CMapName /ViewerTest def\n\
        1 begincodespacerange <00> <FF> endcodespacerange\n\
        1 beginbfchar <58> <03A9> endbfchar\nendcmap end end";
    let cmap = format!("<< /Length {} >>\nstream\n{cmap}\nendstream", cmap.len());
    let pdf = Document::open(make_pdf_with_objects(
        1,
        "/MediaBox [0 0 200 100] /Resources << /Font << /F1 5 0 R >> >>",
        "BT /F1 12 Tf 12 70 Td [(Caf\\351) -310 (X)] TJ\n\
        0 -18 Td /Span << /ActualText <FEFF00660069> >> BDC 3 Tr (X) Tj EMC ET",
        &["<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding /ToUnicode 6 0 R >>", &cmap],
    )).unwrap();
    let content = pdf.page_content(0).unwrap();
    assert_eq!(content.text.len(), 2);
    assert_eq!(content.text[0].text, "Café Ω");
    assert_eq!(content.text[1].text, "fi");
    assert_eq!(content.text[0].rect.x0, 12.0);
    assert!((content.text[0].rect.y0 - 20.4).abs() < 0.01);
    assert!(content.text[0].rect.width() > 25.0);
    assert!(content.text[1].rect.y0 > content.text[0].rect.y0);
    assert!(matches!(pdf.page_content(1), Err(Error::PageNotFound)));
}

#[test]
fn pdf_content_bounds_the_text_in_one_show_operation() {
    let text = "a".repeat(200_001);
    let pdf = Document::open(make_pdf(
        1,
        "/MediaBox [0 0 100 100]",
        &format!("BT 10 70 Td ({text}) Tj ET"),
    ))
    .unwrap();
    assert!(matches!(pdf.page_content(0), Err(Error::Limit)));
}

#[test]
fn pdf_content_rotates_cropped_text_and_resolves_named_and_explicit_goto() {
    let pdf = Document::open(make_pdf_with_catalog(
        2,
        "/MediaBox [0 0 200 120] /CropBox [10 20 180 100] /Rotate 90 \
            /Resources << /Font << /F1 6 0 R >> >> /Annots [7 0 R 8 0 R 9 0 R 10 0 R 11 0 R]",
        "BT /F1 10 Tf 20 60 Td (Title) Tj ET",
        &[
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            "<< /Subtype /Link /Rect [20 35 40 45] /Dest [5 0 R /XYZ 45 70 null] >>",
            "<< /Subtype /Link /Rect [50 35 70 45] /A << /S /GoTo /D (section) >> >>",
            "<< /Subtype /Link /Rect [80 35 100 45] /A << /S /URI /URI (https://example.test/a?b=c) >> >>",
            "<< /Subtype /Link /Rect [110 35 130 45] /A << /S /URI /URI (javascript:alert\\(1\\)) >> >>",
            "<< /Subtype /Link /Rect [140 35 160 45] /F 2 /Dest [5 0 R /Fit] >>",
            "<< /Kids [<< /Limits [(section) (section)] /Names [(section) << /D [5 0 R /FitV 65] >>] >>] >>",
        ],
        "/Names << /Dests 12 0 R >>",
    )).unwrap();
    let content = pdf.page_content(0).unwrap();
    assert_eq!(content.text[0].text, "Title");
    assert_eq!(content.text[0].angle, 90.0);
    assert_eq!(content.links.len(), 3);
    assert_eq!(content.links[0].rect.x0, 15.0);
    assert_eq!(content.links[0].rect.y0, 10.0);
    assert!(matches!(
        content.links[0].destination,
        LinkDestination::Page {
            index: 1,
            left: Some(50.0),
            top: Some(35.0)
        }
    ));
    assert!(matches!(
        content.links[1].destination,
        LinkDestination::Page {
            index: 1,
            left: None,
            top: Some(55.0)
        }
    ));
    assert!(matches!(
        &content.links[2].destination,
        LinkDestination::Uri(href) if href.as_ref() == "https://example.test/a?b=c"
    ));
}

#[test]
fn layout_content_keeps_unicode_positions_and_resolves_anchor_to_layout_page() {
    let json = r##"{
        "v":1,
        "pages":[
            {"size":{"width":180,"height":120},"className":"p-[12pt]","children":[
                {"t":"view","href":"#next","children":[
                    {"t":"text","text":"Référence suivante","className":"text-[10pt]"}
                ]},
                {"t":"view","href":"https://example.test/é","children":[
                    {"t":"text","text":"Web"}
                ]},
                {"t":"svg","asset":0,"className":"w-[30pt] h-[20pt]"}
            ]},
            {"size":{"width":180,"height":120},"className":"p-[24pt]","children":[
                {"t":"text","text":"Ziel","id":"next"}
            ]}
        ]
    }"##;
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="20">
        <text x="1" y="12" font-size="8">Logo</text>
    </svg>"#;
    let fonts = vec![include_bytes!("../../web/src/fonts/NotoSans-Regular.ttf").to_vec()];
    let layout = LayoutDocument::open(json.as_bytes().to_vec(), fonts, vec![svg.to_vec()]).unwrap();
    let content = layout.page_content(0).unwrap();
    assert_eq!(
        content
            .text
            .iter()
            .map(|region| region.text.as_str())
            .collect::<Vec<_>>(),
        ["Référence suivante", "Web", "Logo"]
    );
    assert_eq!(content.text[0].rect.x0, 12.0);
    assert!(content.text[0].rect.width() > 60.0);
    assert_eq!(content.links.len(), 2);
    assert!(matches!(
        content.links[0].destination,
        LinkDestination::Page {
            index: 1,
            left: Some(24.0),
            top: Some(24.0)
        }
    ));
    assert!(matches!(
        &content.links[1].destination,
        LinkDestination::Uri(href) if href.as_ref() == "https://example.test/%C3%A9"
    ));
    assert!(matches!(layout.page_content(2), Err(Error::PageNotFound)));
}

#[test]
fn renders_a_raster_image_under_its_pdf_transform() {
    let bytes = make_pdf_with_objects(
        1,
        "/MediaBox [0 0 30 20] /Resources << /XObject << /Img 5 0 R >> >>",
        "q 20 0 0 10 5 5 cm /Img Do Q",
        &[
            "<< /Type /XObject /Subtype /Image /Width 2 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length 13 >>\nstream\nFF00000000FF>\nendstream",
        ],
    );
    let pdf = Document::open(bytes).unwrap();
    let frame = pdf.render_page(0, 1.0, None).unwrap();
    assert_eq!(pixel(&frame, 7, 10), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, 20, 10), [0, 0, 255, 255]);
    assert_eq!(pixel(&frame, 2, 10), [255; 4]);
}

#[test]
fn renders_a_real_page_with_an_embedded_font() {
    let bytes = include_bytes!("../../fixtures/pdf/letterhead.pdf").to_vec();
    let pdf = Document::open(bytes).unwrap();
    assert_eq!(pdf.page_count(), 1);
    let frame = pdf.render_page(0, 1.0, None).unwrap();
    assert!(
        frame
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| *pixel != [255; 4])
    );
}

fn pixel(frame: &Frame, x: u32, y: u32) -> [u8; 4] {
    let start = ((y * frame.width() + x) * 4) as usize;
    frame.rgba()[start..start + 4].try_into().unwrap()
}

#[test]
fn nested_path_clip_applies_fractional_rectangle_coverage_once() {
    let pdf = Document::open(make_pdf(
        1,
        "/MediaBox [0 0 10 10]",
        "0.5 0 9 10 re W n  -10 -10 m 20 -10 l 5 30 l h W n  0 g 0 0 10 10 re f",
    ))
    .unwrap();
    let frame = pdf.render_page(0, 1.0, None).unwrap();
    assert_eq!(pixel(&frame, 0, 5), [127, 127, 127, 255]);
    assert_eq!(pixel(&frame, 1, 5), [0, 0, 0, 255]);
}

#[test]
fn renders_a_clipped_fill_and_an_even_odd_hole() {
    let bytes = make_pdf(
        1,
        "/MediaBox [0 0 32 32]",
        "q 0 0 20 20 re W n 1 0 0 rg 4 4 24 24 re f Q\n0 0 1 rg 20 20 12 12 re 23 23 5 5 re f*",
    );
    let pdf = Document::open(bytes).unwrap();
    let frame = pdf.render_page(0, 1.0, None).unwrap();
    assert_eq!((frame.width(), frame.height()), (32, 32));
    assert_eq!(frame.rgba().len(), 32 * 32 * 4);
    assert_eq!(pixel(&frame, 8, 24), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, 23, 24), [255; 4]);
    assert_eq!(pixel(&frame, 21, 2), [0, 0, 255, 255]);
    assert_eq!(pixel(&frame, 24, 6), [255; 4]);
}

#[test]
fn reads_late_pages_and_renders_the_rotated_crop_at_scale() {
    let pdf = Document::open(make_pdf(
        360,
        "/MediaBox [0 0 48 48] /CropBox [5 10 25 40] /Rotate 90",
        "0 1 0 rg 0 0 48 48 re f",
    ))
    .unwrap();
    assert_eq!(pdf.page_count(), 360);
    assert_eq!(pdf.page_size(359), Some((30.0, 20.0)));
    assert_eq!(pdf.page_size(360), None);
    let frame = pdf.render_page(359, 2.0, None).unwrap();
    assert_eq!((frame.width(), frame.height()), (60, 40));
    assert_eq!(pixel(&frame, 30, 20), [0, 255, 0, 255]);
    assert!(matches!(
        pdf.render_page(360, 1.0, None),
        Err(Error::PageNotFound)
    ));
}

#[test]
fn renders_layout_glyphs_clips_and_svg_at_more_than_one_scale() {
    let json = br#"{
        "v":1,
        "pages":[
            {"size":{"width":64,"height":64},"children":[
                {"t":"view","className":"h-[20pt] w-[32pt] overflow-hidden rounded-[6pt] bg-red-500","children":[
                    {"t":"view","className":"h-[30pt] w-[45pt] bg-[#0000ff]"}
                ]},
                {"t":"svg","asset":1,"className":"h-[16pt] w-[32pt]"},
                {"t":"text","text":"Invoice 42","className":"text-[8pt]"}
            ]},
            {"size":{"width":40,"height":20},"className":"bg-[#00ff00]"}
        ]
    }"#;
    let asset = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16">
        <g transform="translate(2 2)" opacity=".5">
            <path d="M0 0h16v12H0z" fill="#ff0000"/>
            <path d="M4 10V2" stroke="#000000" stroke-width="2"/>
        </g>
        <text x="20" y="12" font-size="8">A</text>
    </svg>"##;
    let fonts = vec![include_bytes!("../../web/src/fonts/NotoSans-Regular.ttf").to_vec()];
    let document =
        LayoutDocument::open(json.to_vec(), fonts, vec![vec![], asset.to_vec()]).unwrap();
    assert_eq!(document.page_count(), 2);
    assert_eq!(document.page_size(0), Some((64.0, 64.0)));
    assert_eq!(document.page_size(1), Some((40.0, 20.0)));
    assert_eq!(document.page_size(2), None);

    for (scale, multiplier) in [(1.0, 1), (2.0, 2)] {
        let frame = document.render_page(0, scale, None).unwrap();
        assert_eq!(
            (frame.width(), frame.height()),
            (64 * multiplier, 64 * multiplier)
        );
        assert_eq!(pixel(&frame, 0, 0), [255; 4]);
        assert_eq!(
            pixel(&frame, 16 * multiplier, 10 * multiplier),
            [0, 0, 255, 255]
        );
        assert_eq!(pixel(&frame, 33 * multiplier, 10 * multiplier), [255; 4]);
        assert_eq!(
            pixel(&frame, 14 * multiplier, 27 * multiplier),
            [255, 127, 127, 255]
        );
        assert!(
            (37 * multiplier..51 * multiplier)
                .any(|y| { (0..40 * multiplier).any(|x| pixel(&frame, x, y)[0] < 128) }),
            "shaped invoice text is visible"
        );
    }

    let frame = document.render_page(1, 1.0, None).unwrap();
    assert_eq!(pixel(&frame, 5, 5), [0, 255, 0, 255]);
    assert!(matches!(
        document.render_page(2, 1.0, None),
        Err(Error::PageNotFound)
    ));
    assert!(matches!(
        document.render_page(0, f64::NAN, None),
        Err(Error::InvalidScale)
    ));
    assert!(matches!(
        document.render_page(0, 1.0e6, None),
        Err(Error::Limit)
    ));
}

#[test]
fn renders_layout_bitmaps_with_transparent_samples() {
    let mut image = Vec::new();
    let mut encoder = png::Encoder::new(&mut image, 2, 1);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(&[255, 0, 0, 255, 0, 0, 255, 128])
        .unwrap();
    writer.finish().unwrap();

    let json = br#"{"v":1,"pages":[{"size":{"width":32,"height":20},"children":[
        {"t":"image","asset":0,"className":"w-[28pt] h-[14pt]"}
    ]}]}"#;
    let document = LayoutDocument::open(json.to_vec(), vec![], vec![image]).unwrap();
    let frame = document.render_page(0, 1.0, None).unwrap();
    assert_eq!(pixel(&frame, 4, 5), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, 22, 5), [127, 127, 255, 255]);
    assert_eq!(pixel(&frame, 30, 5), [255; 4]);
}

#[test]
fn rejects_malformed_layouts_and_unsupported_svg_paint() {
    assert!(matches!(
        LayoutDocument::open(b"[]".to_vec(), vec![], vec![]),
        Err(Error::InvalidLayout)
    ));
    let json = br#"{"v":1,"pages":[{"children":[{"t":"svg","asset":0}]}]}"#;
    let gradient = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
        <defs><linearGradient id="g"><stop offset="0" stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient></defs>
        <rect width="10" height="10" fill="url(#g)"/>
    </svg>"#;
    let document = LayoutDocument::open(json.to_vec(), vec![], vec![gradient.to_vec()]).unwrap();
    assert!(matches!(
        document.render_page(0, 0.5, None),
        Err(Error::UnsupportedContent)
    ));
}

#[test]
fn bounds_frames_and_allows_a_retry_after_cancellation() {
    let pdf = Document::open(make_pdf(
        1,
        "/MediaBox [0 0 100 100]",
        "0 g 0 0 100 100 re f",
    ))
    .unwrap();
    assert!(matches!(
        pdf.render_page(0, 0.0, None),
        Err(Error::InvalidScale)
    ));
    assert!(matches!(
        pdf.render_page(0, 1000.0, None),
        Err(Error::Limit)
    ));
    let cancelled = AtomicBool::new(true);
    assert!(matches!(
        pdf.render_page(0, 1.0, Some(&cancelled)),
        Err(Error::Cancelled)
    ));
    cancelled.store(false, Ordering::Relaxed);
    let frame = pdf.render_page(0, 1.0, Some(&cancelled)).unwrap();
    assert_eq!(pixel(&frame, 45, 50), [0, 0, 0, 255]);
}

#[test]
fn blends_opaque_and_translucent_paths_in_rgb() {
    for (definition, expected) in [
        ("/BM /Multiply", [0, 128, 0, 255]),
        ("/BM /Multiply /ca 0.5", [127, 128, 0, 255]),
        ("/BM /Screen", [255; 4]),
    ] {
        let page_box = format!(
            "/MediaBox [0 0 40 20] /Resources << /ExtGState << /Blend << {definition} >> >> >>",
        );
        let pdf = Document::open(make_pdf(
            1,
            &page_box,
            "1 .5 0 rg 0 0 40 20 re f /Blend gs 0 1 1 rg 0 0 20 20 re f",
        ))
        .unwrap();
        let frame = pdf.render_page(0, 1.0, None).unwrap();
        assert_eq!(pixel(&frame, 10, 10), expected, "{definition}");
        assert_eq!(pixel(&frame, 30, 10), [255, 128, 0, 255]);
    }
}

#[test]
fn color_blending_preserves_backdrop_luminosity() {
    let pdf = Document::open(make_pdf(
        1,
        "/MediaBox [0 0 20 20] /Resources << /ExtGState << /Blend << /BM /Color >> >> >>",
        ".5 .5 .5 rg 0 0 20 20 re f /Blend gs 0 0 1 rg 0 0 20 20 re f",
    ))
    .unwrap();
    let frame = pdf.render_page(0, 1.0, None).unwrap();
    assert_eq!(pixel(&frame, 10, 10), [112, 112, 255, 255]);
}

#[test]
fn applies_the_image_blend_over_the_existing_page() {
    let pdf = Document::open(make_pdf_with_objects(
        1,
        "/MediaBox [0 0 40 20] /Resources << /ExtGState << /Blend << /BM /Multiply >> >> /XObject << /Img 5 0 R >> >>",
        "1 0 0 rg 0 0 40 20 re f q /Blend gs 20 0 0 20 0 0 cm /Img Do Q",
        &[
            "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length 7 >>\nstream\n0000FF>\nendstream",
        ],
    ))
    .unwrap();
    let frame = pdf.render_page(0, 1.0, None).unwrap();
    assert_eq!(pixel(&frame, 10, 10), [0, 0, 0, 255]);
    assert_eq!(pixel(&frame, 30, 10), [255, 0, 0, 255]);
}

#[test]
fn pdf_content_reverses_space_separated_clusters_and_handles_u32_flags() {
    // ReversedChars with an explicit synthetic space gap between two words:
    // "CBA" followed by a wide kerning gap followed by "FED" reverses to "DEF ABC".
    let pdf = Document::open(make_pdf_with_catalog(
        1,
        "/MediaBox [0 0 200 100] /Resources << /Font << /F1 5 0 R >> >> /Annots [6 0 R 7 0 R]",
        "BT /F1 10 Tf 10 70 Td /ReversedChars BMC [(CBA) -600 (FED)] TJ EMC ET",
        &[
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            // High-bit /F (bit 31 set, > i32::MAX) must still be parsed as u32 without hiding the link.
            "<< /Subtype /Link /Rect [10 10 50 30] /F 2147483652 /A << /S /URI /URI (https://example.test/hi) >> >>",
            // High-bit /Ff (bit 31 set + read-only bit 0) must still preserve the low bits.
            "<< /Subtype /Widget /FT /Tx /T (hi) /V (ok) /Ff 2147483649 /Rect [60 10 120 30] >>",
        ],
        "/AcroForm << /Fields [7 0 R] >>",
    ))
    .unwrap();
    let content = pdf.page_content(0).unwrap();
    assert_eq!(content.text.len(), 1);
    assert_eq!(content.text[0].text, "DEF ABC");
    assert_eq!(content.links.len(), 1);
    assert_eq!(content.fields.len(), 1);
    assert!(content.fields[0].read_only);
}

#[test]
fn pdf_outline_caches_large_named_destination_leaf() {
    let mut names = String::from("<< /Names [");
    for i in 0..300 {
        write!(names, "(dest{i:03}) [4 0 R /XYZ 0 {} null] ", i % 100).unwrap();
    }
    names.push_str("] >>");
    let mut objects: Vec<String> = Vec::new();
    // Object 5: /Outlines root (first = 7, last = 7 + 299)
    let first_item = 7;
    let last_item = first_item + 299;
    objects.push(format!(
        "<< /Type /Outlines /First {first_item} 0 R /Last {last_item} 0 R >>"
    ));
    // Object 6: /Names/Dests leaf
    objects.push(names);
    for i in 0..300 {
        let next = if i + 1 < 300 {
            format!(" /Next {} 0 R", first_item + i + 1)
        } else {
            String::new()
        };
        objects.push(format!(
            "<< /Title (Item {i}) /A << /S /GoTo /D (dest{i:03}) >>{next} >>"
        ));
    }
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let pdf = Document::open(make_pdf_with_catalog(
        1,
        "/MediaBox [0 0 200 100]",
        "",
        &refs,
        "/Outlines 5 0 R /Names << /Dests 6 0 R >>",
    ))
    .unwrap();
    let outline: serde_json::Value = serde_json::from_slice(&pdf.outline_json().unwrap()).unwrap();
    assert_eq!(outline.as_array().unwrap().len(), 300);
    assert_eq!(outline[299]["page"], 0);
}

/// A substitute for a standard font, as the npm package ships it.
fn standard_font(slot: usize) -> Vec<u8> {
    let name = rentnerpdf::viewer::STANDARD_FONT_FILES[slot];
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../web/src/fonts")
            .join(name),
    )
    .unwrap()
}

fn dark_pixels(frame: &Frame) -> usize {
    frame
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|[red, green, blue, _]| {
            0.299 * f64::from(*red) + 0.587 * f64::from(*green) + 0.114 * f64::from(*blue) < 100.0
        })
        .count()
}

#[test]
fn draws_a_standard_font_once_its_substitute_is_supplied() {
    // #383: 48 pt text in Helvetica, which the PDF does not embed, above a
    // blue 4 pt line.
    let pdf = make_pdf_with_objects(
        1,
        "/MediaBox [0 0 595 842] /Resources << /Font << /F1 5 0 R >> >>",
        "BT /F1 48 Tf 72 700 Td (Hallo Welt) Tj ET\n0 0 1 RG 4 w 72 650 m 500 650 l S\n",
        &["<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"],
    );
    let document = Document::open(pdf).unwrap();
    assert_eq!(document.missing_standard_fonts(), 0);

    let line = dark_pixels(&document.render_page(0, 1.0, None).unwrap());
    assert!((1700..1800).contains(&line), "only the line: {line}");
    assert_eq!(document.missing_standard_fonts(), 1);

    document.add_standard_font(0, standard_font(0)).unwrap();
    assert_eq!(document.missing_standard_fonts(), 0);
    let text = dark_pixels(&document.render_page(0, 1.0, None).unwrap()) - line;
    assert!(text > 1000, "the text adds {text} dark pixels");
    assert_eq!(document.missing_standard_fonts(), 0);
}

/// A page that shows text in a font the PDF only names.
#[test]
fn a_page_looks_the_same_whichever_pages_were_drawn_before() {
    let open = |content: &str| {
        let pdf = make_pdf_with_objects(
            3,
            "/MediaBox [0 0 595 842] /Resources << /Font << /F1 7 0 R >> >>",
            content,
            &["<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"],
        );
        let document = Document::open(pdf).unwrap();
        document.add_standard_font(0, standard_font(0)).unwrap();
        document
    };
    // Text over a color, in a clip, turned, and translucent through a blend.
    let text = "0.9 0.8 0.2 rg 60 690 200 40 re f 0.1 0.2 0.6 rg \
                BT /F1 11.3 Tf 72 700 Td (Hallo Welt) Tj 0 -13.7 Td (Rechnung 2027) Tj ET \
                q 80.4 600.6 40 30 re W n BT /F1 40 Tf 70 600 Td (Clip) Tj ET Q \
                BT /F1 24 Tf 0.8 0.6 -0.6 0.8 300 300 Tm (Hallo Welt) Tj ET";
    // The masks of these glyphs need more memory than the pages share.
    let large: String = (0..240)
        .map(|step| {
            format!(
                "BT /F1 {} Tf 20 {} Td (HalloWeltQM) Tj ET ",
                70.0 + f64::from(step) * 0.25,
                700 - step * 2
            )
        })
        .collect();
    // More different glyphs than a page keeps, with text before and after them.
    let mut many = format!("{text} BT ");
    for step in 0..66_000 {
        many.push_str(&format!(
            "/F1 {:.4} Tf ( ) Tj ",
            5.0 + f64::from(step) * 1e-4
        ));
    }
    many.push_str("ET 1 0 0 1 0 -300 cm ");
    many.push_str(text);
    for (content, scales) in [
        (text, &[1.0, 2.0, 1.0, 1.0, 0.7][..]),
        (&large, &[1.0, 1.0, 1.0]),
        (&many, &[1.0, 1.0]),
    ] {
        let shared = open(content);
        for (step, &scale) in scales.iter().enumerate() {
            let page = step % 3;
            let expected = open(content).render_page(page, scale, None).unwrap();
            let frame = shared.render_page(page, scale, None).unwrap();
            assert!(dark_pixels(&frame) > 100);
            assert!(frame.rgba() == expected.rgba(), "step {step} at {scale}");
        }
    }
}

fn named_font_pdf(subtype: &str, base_font: &str) -> Vec<u8> {
    make_pdf_with_objects(
        1,
        "/MediaBox [0 0 200 60] /Resources << /Font << /F1 5 0 R >> >>",
        "BT /F1 20 Tf 20 20 Td (abcAB) Tj ET",
        &[&format!(
            "<< /Type /Font /Subtype /{subtype} /BaseFont /{base_font} >>"
        )],
    )
}

#[test]
fn draws_every_standard_font_with_its_own_substitute() {
    let names = [
        "Helvetica",
        "Helvetica-Bold",
        "Helvetica-Oblique",
        "Helvetica-BoldOblique",
        "Courier",
        "Courier-Bold",
        "Courier-Oblique",
        "Courier-BoldOblique",
        "Times-Roman",
        "Times-Bold",
        "Times-Italic",
        "Times-BoldItalic",
        "Symbol",
        "ZapfDingbats",
    ];
    for (slot, name) in names.iter().enumerate() {
        let document = Document::open(named_font_pdf("Type1", name)).unwrap();
        // Text extraction asks as well; it needs the metrics only.
        assert_eq!(document.page_content(0).unwrap().text.len(), 1, "{name}");
        assert_eq!(document.missing_standard_fonts(), 1 << slot, "{name}");
        assert_eq!(
            dark_pixels(&document.render_page(0, 1.0, None).unwrap()),
            0,
            "{name}"
        );
        // The interpreter also asks for the fonts it falls back to, such as
        // Helvetica.
        assert_ne!(document.missing_standard_fonts() & 1 << slot, 0, "{name}");
        document
            .add_standard_font(slot, standard_font(slot))
            .unwrap();
        assert!(
            dark_pixels(&document.render_page(0, 1.0, None).unwrap()) > 100,
            "{name}"
        );
        assert_eq!(document.missing_standard_fonts() & 1 << slot, 0, "{name}");
    }

    // A simple font the PDF only names, like Arial in office documents, takes
    // the closest standard font: Arial Bold takes Helvetica Bold.
    let document = Document::open(named_font_pdf("TrueType", "Arial-BoldMT")).unwrap();
    document.page_content(0).unwrap();
    assert_eq!(document.missing_standard_fonts(), 1 << 1);
    document.add_standard_font(1, standard_font(1)).unwrap();
    assert!(dark_pixels(&document.render_page(0, 1.0, None).unwrap()) > 100);
    assert_eq!(document.missing_standard_fonts(), 0);
}

#[test]
fn takes_the_symbol_substitute_under_its_other_names() {
    // Office documents name Symbol `SymbolMT` and do not embed it; with a
    // text font in its place, `α` and `≤` showed as `a` and `£`.
    for font in [
        "/Subtype /TrueType /BaseFont /SymbolMT",
        "/Subtype /TrueType /BaseFont /SymbolMT /Encoding /WinAnsiEncoding",
        "/Subtype /TrueType /BaseFont /SymbolMT,BoldItalic",
        "/Subtype /Type1 /BaseFont /Symbol,Bold",
        "/Subtype /Type1 /BaseFont /ABCDEF+Symbol-Italic",
    ] {
        let document = Document::open(make_pdf_with_objects(
            1,
            "/MediaBox [0 0 200 60] /Resources << /Font << /F1 5 0 R >> >>",
            "BT /F1 20 Tf 20 20 Td (a\\243) Tj ET",
            &[&format!("<< /Type /Font {font} >>")],
        ))
        .unwrap();
        assert_eq!(
            document.page_content(0).unwrap().text[0].text,
            "α≤",
            "{font}"
        );
        assert_eq!(document.missing_standard_fonts(), 1 << 12, "{font}");
        document.add_standard_font(12, standard_font(12)).unwrap();
        assert!(
            dark_pixels(&document.render_page(0, 1.0, None).unwrap()) > 50,
            "{font}"
        );
        assert_eq!(document.missing_standard_fonts(), 0, "{font}");
    }
    // A font that only has the word in its name is no Symbol.
    let document = Document::open(named_font_pdf("TrueType", "OpenSymbol")).unwrap();
    document.page_content(0).unwrap();
    assert_eq!(document.missing_standard_fonts(), 1);
}

#[test]
fn refuses_substitutes_it_cannot_read() {
    let document = Document::open(make_pdf(1, "/MediaBox [0 0 100 100]", "")).unwrap();
    let font = standard_font(0);
    assert_eq!(
        document.add_standard_font(0, b"%!PS-AdobeFont-1.0: broken".to_vec()),
        Err(Error::UnsupportedFont)
    );
    assert_eq!(
        document.add_standard_font(14, font.clone()),
        Err(Error::UnsupportedFont)
    );
    assert_eq!(
        document.add_standard_font(0, vec![0; 2 * 1024 * 1024]),
        Err(Error::Limit)
    );
    document.add_standard_font(13, standard_font(13)).unwrap();
    document.add_standard_font(0, font).unwrap();
}
