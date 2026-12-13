#![allow(
    clippy::unwrap_used,
    reason = "the synthetic fixtures and expected pixels are valid"
)]

use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};

use rentnerpdf::viewer::{Document, Error, Frame, LayoutDocument};

fn make_pdf(pages: usize, page_box: &str, content: &str) -> Vec<u8> {
    make_pdf_with_objects(pages, page_box, content, &[])
}

fn make_pdf_with_objects(
    pages: usize,
    page_box: &str,
    content: &str,
    resources: &[&str],
) -> Vec<u8> {
    let mut pdf = String::from("%PDF-1.7\n");
    let mut offsets = vec![0];
    let mut object = |id, data: &str| {
        offsets.push(pdf.len());
        writeln!(pdf, "{id} 0 obj\n{data}\nendobj").unwrap();
    };
    object(1, "<< /Type /Catalog /Pages 2 0 R >>");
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
fn rejects_nonnormal_form_groups() {
    for (form, page) in [
        ("1 1 1 rg 0 0 20 20 re f", "/Blend gs /Form Do"),
        ("/Blend gs 1 1 1 rg 0 0 20 20 re f", "/Form Do"),
    ] {
        let object = format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 20 20] /Group << /S /Transparency /I true >> /Length {} >>\nstream\n{form}\nendstream",
            form.len(),
        );
        let bytes = make_pdf_with_objects(
            1,
            "/MediaBox [0 0 40 20] /Resources << /XObject << /Form 5 0 R >> /ExtGState << /Blend << /BM /Multiply >> >> >>",
            page,
            &[&object],
        );
        let pdf = Document::open(bytes).unwrap();
        assert!(matches!(
            pdf.render_page(0, 0.5, None),
            Err(Error::UnsupportedContent)
        ));
    }
}
