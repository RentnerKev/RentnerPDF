//! Operators, graphics states, optional content and image masks, compared with hayro's
//! rasterization of the same pages.

use crate::paint::{assert_matches, binary, compare, page, render, stream};
use crate::{make_pdf_with_catalog, pixel};

#[test]
fn path_operators_match() {
    let star = "50 95 m 79 5 l 3 60 l 97 60 l 21 5 l";
    let curves = "10 10 m 20 90 60 100 90 50 c 70 30 60 5 v 30 40 10 10 y";
    for shape in [
        star,
        curves,
        "20 20 60 50 re 35 35 30 20 re",
        "10 10 m 90 90 l 90 10 l 10 10 l",
    ] {
        for paint in ["f", "F", "f*", "S", "s", "B", "B*", "b", "b*", "h S"] {
            let content = format!("0.2 0.6 0.9 rg 0.7 0.1 0 RG 5 w 1 j {shape} {paint}");
            assert_matches(&page("", &content, &[]), 2.0, 12, 3.0);
        }
    }
    // Clips cut the next paths, up to the restored state.
    for clip in ["W", "W*"] {
        let content = format!(
            "q {star} h {clip} n 0.2 0.6 0.9 rg 0 0 100 100 re f Q 0.9 0.5 0 rg 0 0 100 10 re f"
        );
        assert_matches(&page("", &content, &[]), 2.0, 12, 3.0);
    }
}

#[test]
fn segments_without_a_start_are_ignored() {
    let content = "0 g 50 50 l 10 10 20 20 30 30 c 10 10 20 20 v 10 10 20 20 y f 10 10 20 20 re f";
    let frame = assert_matches(&page("", content, &[]), 1.0, 2, 0.0);
    assert_eq!(pixel(&frame, 15, 85), [0, 0, 0, 255]);
    assert_eq!(pixel(&frame, 50, 50), [255; 4]);
}

#[test]
fn strokes_match_for_every_cap_join_and_dash() {
    let path = "15 20 m 50 85 l 85 20 l S";
    for cap in 0..3 {
        for join in 0..3 {
            for dash in ["[] 0", "[12 6] 4", "[0 9] 0"] {
                let operators = format!("6 w {cap} J {join} j 3 M {dash} d {path}");
                assert_matches(&page("", &operators, &[]), 2.0, 16, 3.0);
                // A graphics state sets the same.
                let state = format!(
                    "/ExtGState << /G << /Type /ExtGState /LW 6 /LC {cap} /LJ {join} /ML 3 /D [{dash}] >> >>"
                );
                let frame = render(&page(&state, &format!("/G gs {path}"), &[]), 2.0);
                let direct = render(&page("", &operators, &[]), 2.0);
                assert!(frame.rgba() == direct.rgba(), "{state}");
            }
        }
    }
}

#[test]
fn colors_of_fills_and_strokes_match() {
    let spaces = "/ColorSpace << /S [/Separation /Spot /DeviceRGB << /FunctionType 2 /Domain [0 1] /C0 [1 1 1] /C1 [0.9 0.3 0] /N 1 >>] >>";
    let mut content = String::from("8 w\n");
    let colors = [
        ("0.3 g", "0.6 G"),
        ("0.9 0.2 0.1 rg", "0.1 0.5 0.9 RG"),
        ("0.1 0.6 0 0.2 k", "0.8 0 0.3 0 K"),
        ("/DeviceRGB cs 0 0.7 0.2 sc", "/DeviceRGB CS 0.5 0 0.8 SC"),
        ("/DeviceCMYK cs", "/DeviceCMYK CS"),
        ("/S cs 0.4 scn", "/S CS 0.8 SCN"),
        ("/S cs", "/S CS"),
        // A space that does not exist counts as gray.
        ("/Missing cs 0.5 sc", "/Missing CS 0.7 SC"),
    ];
    for (index, (fill, stroke)) in colors.into_iter().enumerate() {
        let (x, y) = (index % 4 * 25, index / 4 * 50);
        let (line, top) = (x + 18, y + 45);
        content.push_str(&format!(
            "{fill} {stroke} {} {} 8 40 re f {line} {} m {line} {top} l S\n",
            x + 3,
            y + 5,
            y + 5
        ));
    }
    assert_matches(&page(spaces, &content, &[]), 2.0, 2, 1.0);
}

#[test]
fn blend_modes_match() {
    for mode in [
        "/Normal",
        "/Multiply",
        "/Screen",
        "/Overlay",
        "/Darken",
        "/Lighten",
        "/ColorDodge",
        "/ColorBurn",
        "/HardLight",
        "/SoftLight",
        "/Difference",
        "/Exclusion",
        "/Hue",
        "/Saturation",
        "/Color",
        "/Luminosity",
        "/Unknown",
        "[/Unknown /Multiply]",
        "[/Unknown]",
    ] {
        let states = format!("/ExtGState << /G << /BM {mode} /ca 0.8 /CA 0.6 >> >>");
        // hayro blends with an empty page, so the backdrop covers the page.
        let content = "0.95 g 0 0 100 100 re f 0.9 0.6 0.2 rg 10 10 50 80 re f 0.1 0.4 0.5 rg 40 5 20 90 re f \
            /G gs 0.3 0.7 0.9 rg 0.8 0.1 0.4 RG 6 w 25 25 60 50 re B";
        let result = compare(&page(&states, content, &[]), 1.0, 8, 2.0);
        assert!(result.is_ok(), "{mode}: {:?}", result.err());
    }
}

#[test]
fn transfer_functions_match() {
    let invert = "<< /FunctionType 2 /Domain [0 1] /C0 [1] /C1 [0] /N 1 >>";
    let dim = "<< /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [0.5] /N 1 >>";
    let image = |space: &str| {
        let count = if space == "/DeviceRGB" { 12 } else { 4 };
        let data: Vec<u8> = (0..count).map(|index| (index * 60 + 20) as u8).collect();
        binary(
            &format!(
                "/Type /XObject /Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace {space}"
            ),
            &data,
        )
    };
    for function in [
        format!("/TR {invert}"),
        format!("/TR2 {dim}"),
        format!("/TR [{invert} {dim} {invert} {dim}]"),
        "/TR2 /Default".to_owned(),
        format!("/TR /Identity /SMask /None /Unknown {invert}"),
    ] {
        let resources =
            format!("/ExtGState << /G << {function} >> >> /XObject << /A 5 0 R /B 6 0 R >>");
        let content = "/G gs 0.2 0.5 0.9 rg 5 5 40 40 re f q 40 0 0 40 55 5 cm /A Do Q \
            q 40 0 0 40 5 55 cm /B Do Q 0.3 g 55 55 40 40 re f";
        let pdf = page(
            &resources,
            content,
            &[&image("/DeviceRGB"), &image("/DeviceGray")],
        );
        assert_matches(&pdf, 2.0, 2, 1.0);
    }
}

/// A page with two layers, 6 and 7, and the content of the page between them.
fn layered(config: &str, memberships: &str, content: &str) -> Vec<u8> {
    make_pdf_with_catalog(
        1,
        &format!(
            "/MediaBox [0 0 100 100] /Resources << /Properties << /A 6 0 R /B 7 0 R {memberships} >> >>"
        ),
        content,
        &[
            "null",
            "<< /Type /OCG /Name (A) >>",
            "<< /Type /OCG /Name (B) >>",
        ],
        &format!("/OCProperties << /OCGs [6 0 R 7 0 R] {config} >>"),
    )
}

#[test]
fn layers_show_as_configured() {
    let content = "0 g /OC /A BDC 0 0 50 50 re f /Span BMC 50 0 50 50 re f EMC EMC \
        /OC /B BDC 0 50 50 50 re f EMC /Span << /Lang (de) >> BDC 50 50 50 50 re f EMC";
    let shown = |pdf: &[u8]| {
        let frame = render(pdf, 1.0);
        [(25, 75), (75, 75), (25, 25), (75, 25)].map(|(x, y)| pixel(&frame, x, y)[0] == 0)
    };
    for (config, layer_a, layer_b) in [
        ("", true, true),
        ("/D << >>", true, true),
        ("/D << /OFF [6 0 R] >>", false, true),
        ("/D << /BaseState /ON /OFF [7 0 R] >>", true, false),
        ("/D << /BaseState /OFF /ON [7 0 R] >>", false, true),
        ("/D << /BaseState /Unchanged >>", true, true),
        (
            "/D << /BaseState /Other /OFF [6 0 R 7 0 R] >>",
            false,
            false,
        ),
    ] {
        let pdf = layered(config, "", content);
        assert_eq!(shown(&pdf), [layer_a, layer_a, layer_b, true], "{config}");
    }

    // Content of a membership shows depending on both layers, of which the first is off.
    for (policy, visible) in [
        ("", true),
        ("/P /AnyOn", true),
        ("/P /AllOn", false),
        ("/P /AnyOff", true),
        ("/P /AllOff", false),
        ("/P /Other", true),
    ] {
        let membership = format!("/M << /Type /OCMD /OCGs [6 0 R 7 0 R] {policy} >>");
        let pdf = make_pdf_with_catalog(
            1,
            "/MediaBox [0 0 100 100] /Resources << /Properties << /M 8 0 R /One 9 0 R /None 10 0 R >> >>",
            "0 g /OC /M BDC 0 0 50 50 re f EMC /OC /One BDC 50 0 50 50 re f EMC \
             /OC /None BDC 0 50 50 50 re f EMC",
            &[
                "null",
                "<< /Type /OCG /Name (A) >>",
                "<< /Type /OCG /Name (B) >>",
                &membership[3..],
                "<< /Type /OCMD /OCGs 6 0 R >>",
                "<< /Type /OCMD >>",
            ],
            "/OCProperties << /OCGs [6 0 R 7 0 R] /D << /OFF [6 0 R] >> >>",
        );
        assert_eq!(shown(&pdf), [visible, false, true, false], "{policy}");
        assert_matches(&pdf, 1.0, 2, 0.0);
    }
}

#[test]
fn layers_hide_images_forms_and_shadings() {
    let shading = "<< /ShadingType 2 /ColorSpace /DeviceGray /Coords [0 0 100 0] /Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [0.5] /N 1 >> >>";
    let image = binary(
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray",
        &[0],
    );
    let mask = binary(
        "/Type /XObject /Subtype /Image /ImageMask true /Width 8 /Height 1 /BitsPerComponent 1",
        &[0x55],
    );
    let form = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /OC 6 0 R",
        "0 g 0 0 100 100 re f",
    );
    for (state, hidden) in [("/OFF [6 0 R]", true), ("", false)] {
        for paint in [
            "/OC /A BDC /S sh EMC",
            "/OC /A BDC 100 0 0 100 0 0 cm /I Do EMC",
            "/OC /A BDC 100 0 0 100 0 0 cm /K Do EMC",
            "/OC /A BDC 100 0 0 100 0 0 cm BI /W 1 /H 1 /BPC 8 /CS /G ID \0 EI EMC",
            "/F Do",
            "/OC /A BDC 10 w 0 50 m 100 50 l S EMC",
        ] {
            let resources = format!(
                "/MediaBox [0 0 100 100] /Resources << /Properties << /A 6 0 R >> /Shading << /S {shading} >> /XObject << /I 7 0 R /F 8 0 R /K 9 0 R >> >>"
            );
            let objects = ["null", "<< /Type /OCG /Name (A) >>", &image, &form, &mask];
            let catalog = format!("/OCProperties << /OCGs [6 0 R] /D << {state} >> >>");
            let pdf = make_pdf_with_catalog(1, &resources, paint, &objects, &catalog);
            let frame = render(&pdf, 1.0);
            let blank = frame.rgba().iter().all(|value| *value == 255);
            assert_eq!(blank, hidden, "{paint}");
        }
    }
}

/// An image of 4 × 4 pixels in steps of both axes.
fn steps(extra: &str) -> String {
    let data: Vec<u8> = (0..16)
        .flat_map(|index| [index % 4 * 80, index / 4 * 80, 120])
        .collect();
    binary(
        &format!(
            "/Type /XObject /Subtype /Image /Width 4 /Height 4 /BitsPerComponent 8 /ColorSpace /DeviceRGB {extra}"
        ),
        &data,
    )
}

#[test]
fn image_masks_match() {
    let gray = |extra: &str, size: u8, bits: u8| {
        let data: Vec<u8> = (0..size * size)
            .map(|index| index.wrapping_mul(37))
            .collect();
        binary(
            &format!(
                "/Type /XObject /Subtype /Image /Width {size} /Height {size} /BitsPerComponent {bits} /ColorSpace /DeviceGray {extra}"
            ),
            &data,
        )
    };
    let stencil = |extra: &str| {
        binary(
            &format!(
                "/Type /XObject /Subtype /Image /ImageMask true /Width 4 /Height 4 /BitsPerComponent 1 {extra}"
            ),
            &[0x50, 0xA0, 0x30, 0xC0],
        )
    };
    for (extra, mask) in [
        ("/SMask 6 0 R", gray("", 4, 8)),
        ("/SMask 6 0 R", gray("", 2, 8)),
        ("/SMask 6 0 R", gray("/Decode [1 0]", 4, 8)),
        ("/SMask 6 0 R", gray("", 4, 4)),
        ("/SMask 6 0 R", gray("/Matte [0.2 0.1 0.4]", 4, 8)),
        ("/SMask 6 0 R", gray("/Matte [0.5]", 4, 8)),
        ("/Mask 6 0 R", stencil("")),
        ("/Mask 6 0 R", stencil("/Decode [1 0]")),
        ("/Mask [0 80 160 255 0 255]", "null".to_owned()),
        (
            "/Mask [0 90 0 90 0 255] /Decode [1 0 1 0 1 0]",
            "null".to_owned(),
        ),
        (
            "/Mask [0 90 0 90 0 255] /Decode [0 0.5 0 1 0 1]",
            "null".to_owned(),
        ),
    ] {
        let content = "0.9 0.9 0.5 rg 0 0 100 100 re f q 80 0 0 80 10 10 cm /I Do Q";
        let pdf = page("/XObject << /I 5 0 R >>", content, &[&steps(extra), &mask]);
        assert_matches(&pdf, 2.0, 3, 1.5);
    }
    // Stencils paint with the current color, or with a pattern.
    for extra in ["", "/Decode [1 0]", "/Interpolate true"] {
        let pattern = stream(
            "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 8 8] /XStep 8 /YStep 8 /Resources << >>",
            "0.9 0 0 rg 0 0 4 8 re f 0 0 0.9 rg 4 0 4 8 re f",
        );
        let content = "0 0.5 0.3 rg q 40 0 0 40 5 5 cm /I Do Q \
            /Pattern cs /P scn q 40 0 0 40 55 55 cm /I Do Q";
        let resources = "/XObject << /I 5 0 R >> /Pattern << /P 6 0 R >>";
        let pdf = page(resources, content, &[&stencil(extra), &pattern]);
        let tolerance = if extra.contains("Interpolate") {
            255
        } else {
            12
        };
        assert_matches(&pdf, 2.0, tolerance, 4.0);
    }
}

#[test]
fn inline_images_match_with_short_and_long_names() {
    let resources = "/ColorSpace << /Pal [/Indexed /DeviceRGB 1 <E01010 1010E0>] >>";
    for image in [
        "BI /W 2 /H 2 /BPC 8 /CS /G /F /AHx ID 00 60 A0 E0> EI",
        "BI /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Filter /ASCIIHexDecode ID 000000 FF0000 00FF00 0000FF> EI",
        "BI /W 2 /H 2 /BPC 8 /CS /CMYK /F [/AHx] ID 00000000 FF000000 00FF0000 000000FF> EI",
        "BI /W 8 /H 2 /IM true /D [1 0] /F /AHx ID A5 5A> EI",
        "BI /W 8 /H 2 /BPC 1 /CS /Pal /F /AHx ID A5 5A> EI",
        "BI /W 8 /H 2 /BPC 1 /CS [/I /RGB 1 <00FF00FF00FF>] /F /AHx ID A5 5A> EI",
    ] {
        let content = format!("0.2 0.7 0.4 rg q 80 0 0 80 10 10 cm {image} Q");
        let result = compare(&page(resources, &content, &[]), 2.0, 2, 1.0);
        assert!(result.is_ok(), "{image}: {:?}", result.err());
    }
}
