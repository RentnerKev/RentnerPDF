//! Patterns, soft masks and transparency groups on rasterized pages. Where hayro draws the
//! same content, the pages are compared with its rasterization.

use hayro::RenderCache;
use hayro::hayro_syntax::Pdf;
use rentnerpdf::viewer::{Document, Error, Frame};

use crate::raster::{Raster, rasterize_page};
use crate::{make_pdf_with_objects, pixel};

const RED_TO_BLUE: &str = "<< /FunctionType 2 /Domain [0 1] /C0 [1 0 0] /C1 [0 0 1] /N 1 >>";

/// A page of 100 × 100 points. Its `objects` are numbered from 5.
pub(crate) fn page(resources: &str, content: &str, objects: &[&str]) -> Vec<u8> {
    let page_box = format!("/MediaBox [0 0 100 100] /Resources << {resources} >>");
    make_pdf_with_objects(1, &page_box, content, objects)
}

pub(crate) fn stream(dictionary: &str, content: &str) -> String {
    let length = content.len();
    format!("<< {dictionary} /Length {length} >>\nstream\n{content}\nendstream")
}

/// A stream whose bytes are written as hexadecimal digits.
pub(crate) fn binary(dictionary: &str, data: &[u8]) -> String {
    let digits: String = data.iter().map(|byte| format!("{byte:02x}")).collect();
    stream(
        &format!("{dictionary} /Filter /ASCIIHexDecode"),
        &format!("{digits}>"),
    )
}

fn form(group: &str, content: &str) -> String {
    stream(
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Group << /S /Transparency {group} >>"
        ),
        content,
    )
}

fn tiling(dictionary: &str, content: &str) -> String {
    stream(
        &format!("/Type /Pattern /PatternType 1 /TilingType 1 /Resources << >> {dictionary}"),
        content,
    )
}

fn shading_pattern(shading: &str, dictionary: &str) -> String {
    format!("<< /Type /Pattern /PatternType 2 /Shading << {shading} >> {dictionary} >>")
}

#[track_caller]
pub(crate) fn render(pdf: &[u8], scale: f64) -> Frame {
    Document::open(pdf.to_vec())
        .unwrap()
        .render_page(0, scale, None)
        .unwrap()
}

fn error(pdf: Vec<u8>, scale: f64) -> Option<Error> {
    Document::open(pdf)
        .unwrap()
        .render_page(0, scale, None)
        .err()
}

fn reference(pdf: &[u8], scale: f32) -> Raster {
    let pdf = Pdf::new(pdf.to_vec()).unwrap();
    rasterize_page(&pdf.pages()[0], &RenderCache::new(), scale)
}

/// Compare a page with hayro's rasterization.
///
/// `edges` is the share of pixels, in percent, that may differ by more than `tolerance`
/// because both renderers sample the edges of shapes in their own way.
#[track_caller]
pub(crate) fn assert_matches(pdf: &[u8], scale: f32, tolerance: u8, edges: f64) -> Frame {
    match compare(pdf, scale, tolerance, edges) {
        Ok(frame) => frame,
        Err(difference) => panic!("{difference}"),
    }
}

/// Compare a page like [`assert_matches`], with the difference as the error.
pub(crate) fn compare(pdf: &[u8], scale: f32, tolerance: u8, edges: f64) -> Result<Frame, String> {
    let frame = render(pdf, f64::from(scale));
    let expected = reference(pdf, scale);
    assert_eq!(
        (frame.width(), frame.height()),
        (expected.width, expected.height)
    );
    let colors = expected
        .rgb
        .iter()
        .collect::<std::collections::HashSet<_>>();
    if colors.len() < 2 {
        return Err("the page is empty".to_owned());
    }
    let mut differing = 0;
    let mut largest = (0, String::new());
    for (x, y) in (0..frame.height()).flat_map(|y| (0..frame.width()).map(move |x| (x, y))) {
        let [red, green, blue, _] = pixel(&frame, x, y);
        let reference = expected.pixel(x, y);
        let difference = reference
            .into_iter()
            .zip([red, green, blue])
            .map(|(a, b)| a.abs_diff(b))
            .max()
            .unwrap_or_default();
        differing += u32::from(difference > tolerance);
        if difference > largest.0 {
            let pixels = format!("{reference:?} expected, {:?} drawn", [red, green, blue]);
            largest = (difference, format!("{x}, {y}: {pixels}"));
        }
    }
    let share = f64::from(differing) * 100.0 / f64::from(frame.width() * frame.height());
    if share > edges {
        return Err(format!(
            "{share:.2} % of the pixels differ by more than {tolerance}, most at {}",
            largest.1
        ));
    }
    Ok(frame)
}

#[test]
fn shades_along_an_axis_with_and_without_extension() {
    for (extend, outside) in [("true true", [255, 0, 0, 255]), ("false false", [255; 4])] {
        let shading = format!(
            "/ShadingType 2 /ColorSpace /DeviceRGB /Coords [30 20 70 40] /Function {RED_TO_BLUE} /Extend [{extend}]"
        );
        let pattern = page(
            "/Pattern << /P 5 0 R >>",
            "/Pattern cs /P scn 5 5 90 90 re f",
            &[&shading_pattern(&shading, "/Matrix [1 0 0 1 0 10]")],
        );
        let operator = page(
            &format!("/Shading << /S << {shading} >> >>"),
            "q 10 10 m 90 10 l 50 90 l h W n /S sh Q",
            &[],
        );
        let frame = assert_matches(&pattern, 2.0, 3, 1.0);
        assert_eq!(pixel(&frame, 20, 180), outside);
        assert_matches(&operator, 2.0, 3, 1.5);
    }
}

#[test]
fn shades_between_circles_with_and_without_extension() {
    for extend in ["true true", "false false", "true false", "false true"] {
        for circles in ["50 50 10 50 50 40", "30 30 5 65 65 20", "30 50 20 70 50 20"] {
            let shading = format!(
                "/ShadingType 3 /ColorSpace /DeviceRGB /Coords [{circles}] /Function {RED_TO_BLUE} /Extend [{extend}]"
            );
            let pdf = page(
                "/Pattern << /P 5 0 R >>",
                "/Pattern cs /P scn 5 5 90 90 re f",
                &[&shading_pattern(&shading, "")],
            );
            assert_matches(&pdf, 2.0, 4, 1.0);
        }
    }
}

#[test]
fn shading_paints_its_background_and_stays_within_its_box() {
    let shading = format!(
        "/ShadingType 2 /ColorSpace /DeviceRGB /Coords [40 0 60 0] /Function {RED_TO_BLUE} /Background [0 1 0] /BBox [20 20 80 80]"
    );
    let pdf = page(
        "/Pattern << /P 5 0 R >> /ExtGState << /Half << /ca 0.5 >> >>",
        "/Half gs /Pattern cs /P scn 0 0 100 100 re f",
        &[&shading_pattern(&shading, "")],
    );
    let frame = assert_matches(&pdf, 1.0, 3, 1.0);
    assert_eq!(pixel(&frame, 10, 50), [255; 4]);
    let [red, green, blue, _] = pixel(&frame, 30, 50);
    assert!(red.abs_diff(127) <= 1 && green == 255 && blue.abs_diff(127) <= 1);
}

#[test]
fn evaluates_a_function_for_every_pixel() {
    let function = stream(
        "/FunctionType 4 /Domain [0 1 0 1] /Range [0 1 0 1 0 1]",
        "{ 2 copy mul }",
    );
    let pdf = page(
        "/Pattern << /P 5 0 R >>",
        "/Pattern cs /P scn 0 0 100 100 re f",
        &[
            &shading_pattern(
                "/ShadingType 1 /ColorSpace /DeviceRGB /Matrix [50 20 -20 50 35 15] /Function 6 0 R",
                "",
            ),
            &function,
        ],
    );
    assert_matches(&pdf, 2.0, 3, 1.0);
}

/// A triangle mesh with one byte for each flag, coordinate and color component.
fn triangles() -> String {
    let vertices: [[u8; 6]; 4] = [
        [0, 20, 20, 255, 0, 0],
        [0, 235, 40, 0, 255, 0],
        [0, 120, 235, 0, 0, 255],
        [1, 250, 250, 255, 255, 0],
    ];
    binary(
        "/ShadingType 4 /ColorSpace /DeviceRGB /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 100 0 100 0 1 0 1 0 1]",
        vertices.as_flattened(),
    )
}

/// A Coons patch with curved borders.
fn patch() -> String {
    let points: [[u8; 2]; 12] = [
        [30, 30],
        [10, 90],
        [60, 160],
        [30, 220],
        [90, 250],
        [160, 190],
        [220, 220],
        [250, 160],
        [190, 90],
        [220, 30],
        [160, 10],
        [90, 60],
    ];
    let colors: [[u8; 3]; 4] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]];
    let mut data = vec![0];
    data.extend_from_slice(points.as_flattened());
    data.extend_from_slice(colors.as_flattened());
    binary(
        "/ShadingType 6 /ColorSpace /DeviceRGB /BitsPerCoordinate 8 /BitsPerComponent 8 /BitsPerFlag 8 /Decode [0 100 0 100 0 1 0 1 0 1]",
        &data,
    )
}

#[test]
fn interpolates_the_colors_of_meshes() {
    for mesh in [triangles(), patch()] {
        let pdf = page(
            "/Shading << /S 5 0 R >> /Pattern << /P << /PatternType 2 /Shading 5 0 R >> >>",
            "q 0 0 100 100 re W n /S sh Q",
            &[&mesh],
        );
        // hayro samples a mesh in the corner of each pixel instead of its center.
        assert_matches(&pdf, 3.0, 4, 1.5);
    }
}

#[test]
fn repeats_colored_and_uncolored_cells() {
    for (step, matrix) in [
        // Steps larger than the cell, drawn cell by cell and as one repeated tile.
        ("/XStep 25 /YStep 30", ""),
        ("/XStep 12 /YStep 13", ""),
        ("/XStep -12 /YStep 13", "/Matrix [1 0 0 -1 3 50]"),
        // Adjacent and overlapping cells.
        ("/XStep 10 /YStep 10", ""),
        ("/XStep 7 /YStep 10", ""),
    ] {
        let cell = format!("/BBox [0 0 10 10] {step} {matrix}");
        let colored = tiling(
            &format!("/PaintType 1 {cell}"),
            "1 0.5 0 rg 0 0 5 5 re f 0 0 1 rg 5 5 4 3 re f",
        );
        let uncolored = tiling(&format!("/PaintType 2 {cell}"), "2 2 6 6 re f");
        let pdf = page(
            "/Pattern << /C 5 0 R /U 6 0 R >> /ColorSpace << /Cs [/Pattern /DeviceRGB] >>",
            "/Pattern cs /C scn 0 0 100 60 re f /Cs cs 0 0.6 0.3 /U scn 10 60 80 40 re f",
            &[&colored, &uncolored],
        );
        assert_matches(&pdf, 2.0, 4, 1.0);
    }
}

#[test]
fn repeats_cells_along_a_rotated_matrix() {
    for step in ["/XStep 25 /YStep 30", "/XStep 12 /YStep 13"] {
        let cell = format!("/PaintType 1 /BBox [0 0 10 10] {step} /Matrix [0.8 0.6 -0.6 0.8 10 0]");
        let pdf = page(
            "/Pattern << /P 5 0 R >>",
            "/Pattern cs /P scn 0 0 100 100 re f",
            &[&tiling(&cell, "0.8 0 0.2 rg 0 0 10 10 re f")],
        );
        // hayro interpolates the edges of rotated cells.
        assert_matches(&pdf, 4.0, 32, 8.0);
    }
}

#[test]
fn adjacent_cells_leave_no_line_between_them() {
    let cell = tiling(
        "/PaintType 1 /BBox [0 0 7.3 7.3] /XStep 7.3 /YStep 7.3 /Matrix [1 0 0 1 0.4 0.7]",
        "0 0 0 rg 0 0 7.3 7.3 re f",
    );
    let pdf = page(
        "/Pattern << /P 5 0 R >>",
        "/Pattern cs /P scn 0 0 100 100 re f",
        &[&cell],
    );
    let frame = render(&pdf, 1.0);
    assert!(
        frame
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .all(|&color| color == [0, 0, 0, 255])
    );
}

#[test]
fn paints_the_content_of_an_uncolored_cell_in_the_current_color() {
    // The text of the cell is drawn with a Type 3 font, whose glyph is a square.
    let cell = stream(
        "/Type /Pattern /PatternType 1 /PaintType 2 /TilingType 1 /BBox [0 0 50 50] /XStep 50 /YStep 50 /Resources << /Font << /F 6 0 R >> >>",
        "BT /F 40 Tf (a) Tj ET",
    );
    let font = "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1 1] /FontMatrix [1 0 0 1 0 0] /FirstChar 97 /LastChar 97 /Widths [1] /Encoding << /Differences [97 /square] >> /CharProcs << /square 7 0 R >> /Resources << >> >>";
    let glyph = stream("", "1 0 0 0 1 1 d1 0 0 1 1 re f");
    let pdf = page(
        "/Pattern << /P 5 0 R >> /ColorSpace << /Cs [/Pattern /DeviceRGB] >>",
        "/Cs cs 0 0 1 /P scn 0 0 100 100 re f",
        &[&cell, font, &glyph],
    );
    let frame = render(&pdf, 1.0);
    assert_eq!(pixel(&frame, 20, 80), [0, 0, 255, 255]);
    assert_eq!(pixel(&frame, 45, 80), [255; 4]);
}

#[test]
fn paints_strokes_text_and_stencils_with_a_gradient() {
    let shading = format!(
        "/ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 100 0] /Function {RED_TO_BLUE} /Extend [true true]"
    );
    let stencil = binary(
        "/Type /XObject /Subtype /Image /Width 8 /Height 2 /ImageMask true /BitsPerComponent 1",
        &[0b1010_1010, 0b0101_0101],
    );
    let pdf = page(
        "/Pattern << /P 5 0 R >> /XObject << /Im 6 0 R >> /Font << /F 7 0 R >>",
        "/Pattern cs /Pattern CS /P scn /P SCN 6 w 10 10 m 50 30 l 90 10 l S BT /F 40 Tf 8 45 Td (Text) Tj ET q 80 0 0 12 10 82 cm /Im Do Q",
        &[
            &shading_pattern(&shading, ""),
            &stencil,
            "<< /Type /Font /Subtype /TrueType /BaseFont /OpenSans /Encoding /WinAnsiEncoding /FirstChar 84 /LastChar 120 /Widths [ 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 600 ] /FontDescriptor 8 0 R >>",
            "<< /Type /FontDescriptor /FontName /OpenSans /Flags 32 /FontBBox [-500 -300 1500 1100] /ItalicAngle 0 /Ascent 1000 /Descent -300 /CapHeight 700 /StemV 80 /FontFile2 9 0 R >>",
            &binary(
                "",
                include_bytes!("../../../fixtures/fonts/OpenSans-Variable-Subset.ttf"),
            ),
        ],
    );
    // hayro hints the outlines of text.
    let frame = assert_matches(&pdf, 4.0, 48, 1.5);
    assert!(
        (0..400).any(|x| pixel(&frame, x, 180) != [255; 4]),
        "no text"
    );
    // The gradient spans the page, not the single object.
    let [red, _, blue, _] = pixel(&frame, 4 * 12, 400 - 4 * 11);
    assert!(red > 200 && blue < 55);
    let [red, _, blue, _] = pixel(&frame, 4 * 88, 400 - 4 * 11);
    assert!(red < 55 && blue > 200);
}

#[test]
fn masks_objects_with_alpha_and_luminosity() {
    let gradient = "/Shading << /S << /ShadingType 2 /ColorSpace /DeviceGray /Coords [0 0 100 0] /Function << /FunctionType 2 /Domain [0 1] /C0 [0] /C1 [1] /N 1 >> >> >>";
    let luminosity = stream(
        &format!(
            "/Type /XObject /Subtype /Form /BBox [10 10 90 90] /Group << /S /Transparency /CS /DeviceGray >> /Resources << {gradient} >>"
        ),
        "/S sh",
    );
    let alpha = stream(
        "/Type /XObject /Subtype /Form /BBox [10 10 90 90] /Group << /S /Transparency >> /Resources << /ExtGState << /Half << /ca 0.5 >> >> >>",
        "/Half gs 0 0 60 60 re f 40 40 60 60 re f",
    );
    let inverted = "<< /FunctionType 2 /Domain [0 1] /C0 [1] /C1 [0] /N 1 >>";
    for (mask, outside) in [
        ("/S /Luminosity /G 5 0 R".to_owned(), [255; 4]),
        ("/S /Alpha /G 6 0 R".to_owned(), [255; 4]),
        // The backdrop color and the transfer function apply outside the group as well.
        (
            "/S /Luminosity /G 5 0 R /BC [1]".to_owned(),
            [0, 0, 255, 255],
        ),
        (
            format!("/S /Luminosity /G 5 0 R /TR {inverted}"),
            [0, 0, 255, 255],
        ),
        (
            format!("/S /Alpha /G 6 0 R /TR {inverted}"),
            [0, 0, 255, 255],
        ),
    ] {
        let resources = format!(
            "/ExtGState << /Mask << /SMask << {mask} >> >> /None << /SMask /None >> >> /XObject << /Form 7 0 R >>"
        );
        let objects = [
            luminosity.as_str(),
            alpha.as_str(),
            &form("", "0 0 1 rg 0 0 100 100 re f"),
        ];
        for content in [
            "/Mask gs 0 0 1 rg 0 0 100 100 re f /None gs 1 0 0 rg 0 0 5 5 re f",
            "/Mask gs 0 0 1 rg 0 0 100 50 re f 0 50 m 100 50 l 100 100 l 0 100 l h f",
            "/Mask gs /Form Do",
        ] {
            let pdf = page(&resources, content, &objects);
            let frame = assert_matches(&pdf, 2.0, 3, 1.0);
            assert_eq!(pixel(&frame, 190, 190), outside, "{mask}: {content}");
        }
    }
}

#[test]
fn masks_images() {
    let image = binary(
        "/Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceRGB /BitsPerComponent 8",
        &[255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0],
    );
    let masked = binary(
        "/Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceGray /BitsPerComponent 8 /SMask 7 0 R",
        &[0, 85, 170, 255],
    );
    let values = binary(
        "/Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceGray /BitsPerComponent 8",
        &[255, 128, 64, 0],
    );
    let group = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Group << /S /Transparency /CS /DeviceGray >>",
        "0.5 g 0 0 100 100 re f 1 g 50 50 35 0 360 re 30 30 40 40 re f",
    );
    let pdf = page(
        "/XObject << /Im 5 0 R /Masked 6 0 R >> /ExtGState << /Mask << /SMask << /S /Luminosity /G 8 0 R >> >> >>",
        "q 40 0 0 40 5 5 cm /Masked Do Q /Mask gs 90 0 0 90 5 5 cm /Im Do",
        &[&image, &masked, &values, &group],
    );
    assert_matches(&pdf, 2.0, 3, 1.5);
}

#[test]
fn blends_objects_with_the_backdrop_of_their_group() {
    let render_group = |group: &str, page_content: &str, content: &str| {
        let form = stream(
            &format!(
                "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Group << /S /Transparency {group} >>"
            ),
            content,
        );
        let pdf = page(
            "/XObject << /Form 5 0 R >> /ExtGState << /Multiply << /BM /Multiply >> /Half << /ca 0.5 >> /Plain << /ca 1 /BM /Normal >> >>",
            page_content,
            &[&form],
        );
        let frame = render(&pdf, 0.5);
        pixel(&frame, 25, 25)
    };
    let red_on_page = "/Multiply gs 1 0 0 rg 0 0 100 100 re f";
    let green_page = "0 1 0 rg 0 0 100 100 re f";
    let cases = [
        // The group as a whole is blended.
        (
            "/I true",
            "/Multiply gs",
            "1 0 0 rg 0 0 100 100 re f",
            [0, 0, 0],
        ),
        ("", "/Multiply gs", "1 0 0 rg 0 0 100 100 re f", [0, 0, 0]),
        // Only a group that is not isolated shows its backdrop to the objects.
        ("", "", red_on_page, [0, 0, 0]),
        ("/I true", "", red_on_page, [255, 0, 0]),
        // With an opacity of one half, half of the page remains below the group.
        ("", "/Half gs", red_on_page, [0, 127, 0]),
        ("/I true", "/Half gs", red_on_page, [128, 127, 0]),
        // The objects of the group are part of the backdrop as well.
        (
            "/I true",
            "/Half gs",
            "0 1 1 rg 0 0 100 100 re f /Multiply gs 1 0 1 rg 0 0 100 100 re f",
            [0, 127, 128],
        ),
    ];
    for (group, state, content, expected) in cases {
        let [red, green, blue, alpha] =
            render_group(group, &format!("{green_page} {state} /Form Do"), content);
        assert!(
            [red, green, blue]
                .into_iter()
                .zip(expected)
                .all(|(color, expected)| color.abs_diff(expected) <= 1)
                && alpha == 255,
            "{group} {state}: {red} {green} {blue}"
        );
    }
}

#[test]
fn refuses_blending_without_a_known_backdrop() {
    let resources = "/XObject << /Form 5 0 R >> /Pattern << /P 5 0 R >> /ExtGState << /Multiply << /BM /Multiply >> >>";
    let knockout = form("/K true", "/Multiply gs 1 0 0 rg 0 0 100 100 re f");
    let cell = stream(
        "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 10 10] /XStep 10 /YStep 10 /Resources << /ExtGState << /Multiply << /BM /Multiply >> >> >>",
        "/Multiply gs 1 0 0 rg 0 0 5 5 re f",
    );
    for (content, object) in [
        ("/Form Do", knockout),
        ("/Pattern cs /P scn 0 0 100 100 re f", cell),
    ] {
        let pdf = page(resources, content, &[&object]);
        assert!(matches!(error(pdf, 1.0), Some(Error::UnsupportedContent)));
    }
}

#[test]
fn composites_a_type3_run_as_one_object() {
    let font = "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1 1] /FontMatrix [1 0 0 1 0 0] /FirstChar 97 /LastChar 97 /Widths [1] /Encoding << /Differences [97 /square] >> /CharProcs << /square 6 0 R >> /Resources << >> >>";
    // The glyph draws the same square twice, which must not be blended with itself.
    let glyph = stream("", "1 0 d0 1 0.5 1 rg 0 0 1 1 re f 0 0 1 1 re f");
    let mask = stream(
        "/Type /XObject /Subtype /Form /BBox [0 0 50 100] /Group << /S /Transparency /CS /DeviceGray >>",
        "1 g 0 0 50 100 re f",
    );
    let pdf = page(
        "/Font << /F 5 0 R >> /ExtGState << /State << /BM /Multiply /SMask << /S /Luminosity /G 7 0 R >> >> >>",
        "/State gs BT /F 80 Tf 10 10 Td (a) Tj ET",
        &[font, &glyph, &mask],
    );
    let frame = render(&pdf, 1.0);
    let [red, green, blue, _] = pixel(&frame, 30, 50);
    assert!(red == 255 && green.abs_diff(128) <= 1 && blue == 255);
    assert_eq!(pixel(&frame, 70, 50), [255; 4]);
}

#[test]
fn renders_a_page_without_its_background() {
    let shading = format!(
        "/ShadingType 2 /ColorSpace /DeviceRGB /Coords [0 0 100 0] /Function {RED_TO_BLUE} /Extend [true true]"
    );
    let pdf = page(
        "/Pattern << /P 5 0 R >> /ExtGState << /Half << /ca 0.5 >> /Multiply << /BM /Multiply >> >>",
        "0 1 0 rg 0 0 20 100 re f q /Half gs 1 0 0 rg 20 0 20 100 re f Q q /Pattern cs /P scn 40 0 20 100 re f Q /Multiply gs 0 0 1 rg 60 0 20 100 re f",
        &[&shading_pattern(&shading, "")],
    );
    let document = Document::open(pdf).unwrap();
    let frame = document.render_page_transparent(0, 1.0, None).unwrap();
    assert_eq!(pixel(&frame, 10, 50), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 30, 50), [255, 0, 0, 128]);
    assert_eq!(pixel(&frame, 50, 50)[3], 255);
    assert_eq!(pixel(&frame, 70, 50), [0, 0, 255, 255]);
    assert_eq!(pixel(&frame, 90, 50), [0; 4]);

    // Composited over white, the frame equals the page.
    let opaque = document.render_page(0, 1.0, None).unwrap();
    let pixels = frame.rgba().as_chunks::<4>().0;
    for (&[red, green, blue, alpha], page) in pixels.iter().zip(opaque.rgba().as_chunks::<4>().0) {
        for (color, &page) in [red, green, blue].into_iter().zip(page) {
            let over =
                (f32::from(color) * f32::from(alpha) + 255.0 * (255.0 - f32::from(alpha))) / 255.0;
            assert!((over - f32::from(page)).abs() <= 1.5);
        }
    }
}

#[test]
fn renders_the_letterhead_with_all_features() {
    let pdf = include_bytes!("../../../fixtures/pdf/letterhead-features.pdf");
    assert_matches(pdf, 1.0, 8, 1.0);
    assert_matches(pdf, 2.0, 8, 0.5);
    let letterhead = Document::open(pdf.to_vec()).unwrap();
    let frame = letterhead.render_page_transparent(0, 1.0, None).unwrap();
    assert!(
        frame
            .rgba()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|color| color[3] == 0)
    );
}

/// Patterns that paint with the next pattern. The last one is a single square.
fn nested_patterns(count: usize, dictionary: &str) -> Vec<String> {
    (0..count)
        .map(|index| {
            let resources = format!("/Resources << /Pattern << /P {} 0 R >> >>", index + 6);
            let content = if index + 1 < count {
                "/Pattern cs /P scn 0 0 100 100 re f"
            } else {
                "0 0 2 2 re f"
            };
            stream(
                &format!(
                    "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 {resources} {dictionary}"
                ),
                content,
            )
        })
        .collect()
}

/// Groups that are drawn through the luminosity of the next group.
fn nested_masks(count: usize) -> Vec<String> {
    (0..count)
        .map(|index| {
            let next = index + 6;
            let state = if index + 1 < count { "/Mask gs" } else { "" };
            stream(
                &format!(
                    "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Group << /S /Transparency /CS /DeviceGray >> /Resources << /ExtGState << /Mask << /SMask << /S /Luminosity /G {next} 0 R >> >> >> >>"
                ),
                &format!("{state} 1 g 0 0 100 100 re f"),
            )
        })
        .collect()
}

/// Type 3 fonts whose glyph shows the glyph of the next font several times.
fn nested_fonts(count: usize) -> Vec<String> {
    (0..count)
        .flat_map(|index| {
            let glyph = 6 + 2 * index;
            let next = glyph + 1;
            let content = if index + 1 < count {
                "1 0 d0 BT /F 1 Tf (aaaaaaaaaaaaaaaa) Tj ET"
            } else {
                "1 0 d0 0 0 1 1 re f"
            };
            [
                format!(
                    "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1 1] /FontMatrix [1 0 0 1 0 0] /FirstChar 97 /LastChar 97 /Widths [1] /Encoding << /Differences [97 /a] >> /CharProcs << /a {glyph} 0 R >> /Resources << /Font << /F {next} 0 R >> >> >>"
                ),
                stream("", content),
            ]
        })
        .collect()
}

#[test]
fn bounds_the_work_of_hostile_patterns_and_masks() {
    let fill = "/Pattern cs /P scn 0 0 100 100 re f";
    let pattern = "/Pattern << /P 5 0 R >>";
    let mask = "/ExtGState << /Mask << /SMask << /S /Luminosity /G 5 0 R >> >> >>";
    let program = format!("{{ {} }}", "dup mul ".repeat(20_000));
    let shading =
        "/ShadingType 1 /ColorSpace /DeviceGray /Matrix [100 0 0 100 0 0] /Function 6 0 R";
    let cases = [
        (
            "overlapping cells",
            pattern,
            vec![tiling(
                "/PaintType 1 /BBox [0 0 1000 1000] /XStep 0.01 /YStep 0.01",
                "0 0 1000 1000 re f",
            )],
            fill,
        ),
        (
            "deeply nested patterns",
            pattern,
            nested_patterns(12, "/BBox [0 0 50 50] /XStep 60 /YStep 60"),
            fill,
        ),
        (
            "many cells with patterns of many cells",
            pattern,
            nested_patterns(
                8,
                "/BBox [0 0 100 100] /XStep 102 /YStep 102 /Matrix [0.25 0 0 0.25 0 0]",
            ),
            fill,
        ),
        (
            "deeply nested masks",
            mask,
            nested_masks(12),
            "/Mask gs 0 0 100 100 re f",
        ),
        (
            "deeply nested glyphs",
            "/Font << /F 5 0 R >>",
            nested_fonts(12),
            "BT /F 10 Tf (a) Tj ET",
        ),
        (
            "many glyphs of many glyphs",
            "/Font << /F 5 0 R >>",
            nested_fonts(7),
            "BT /F 10 Tf (a) Tj ET",
        ),
        (
            "a slow function",
            pattern,
            vec![
                shading_pattern(shading, ""),
                stream("/FunctionType 4 /Domain [0 1 0 1] /Range [0 1]", &program),
            ],
            fill,
        ),
    ];
    for (name, resources, objects, content) in cases {
        let started = std::time::Instant::now();
        let objects: Vec<&str> = objects.iter().map(String::as_str).collect();
        let pdf = page(resources, content, &objects);
        assert!(
            matches!(error(pdf, 4.0), Some(Error::Limit)),
            "{name}: not limited"
        );
        // Debug builds take far longer than release builds.
        let seconds = started.elapsed().as_secs();
        assert!(seconds < 20, "{name}: {seconds} s");
    }
}

#[test]
fn ends_content_that_contains_itself() {
    let pattern = "/Pattern << /P 5 0 R >>";
    let fill = "/Pattern cs /P scn 0 0 100 100 re f";
    for step in ["/XStep 60 /YStep 60", "/XStep 5 /YStep 5"] {
        let cell = stream(
            &format!(
                "/Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 50 50] {step} /Resources << {pattern} >>"
            ),
            fill,
        );
        render(&page(pattern, fill, &[&cell]), 1.0);
    }
    let state = "/ExtGState << /Mask << /SMask << /S /Luminosity /G 5 0 R >> >> >>";
    let group = stream(
        &format!(
            "/Type /XObject /Subtype /Form /BBox [0 0 100 100] /Group << /S /Transparency /CS /DeviceGray >> /Resources << {state} >>"
        ),
        "/Mask gs 1 g 0 0 100 100 re f",
    );
    render(&page(state, "/Mask gs 0 0 100 100 re f", &[&group]), 1.0);
}

#[test]
fn draws_tiny_cells_huge_steps_and_degenerate_matrices() {
    for (dictionary, expected) in [
        // The cells are smaller than a pixel, a quarter of them is painted.
        ("/BBox [0 0 0.01 0.01] /XStep 0.01 /YStep 0.01", None),
        // Only the first cell is visible.
        (
            "/BBox [0 0 100 100] /XStep 1000000000000 /YStep 1000000000000",
            Some([0, 0, 0, 255]),
        ),
        // The pattern space has no area.
        (
            "/BBox [0 0 10 10] /XStep 10 /YStep 10 /Matrix [1 1 1 1 0 0]",
            Some([255; 4]),
        ),
        (
            "/BBox [0 0 10 10] /XStep 10 /YStep 10 /Matrix [0 0 0 0 0 0]",
            Some([255; 4]),
        ),
    ] {
        let cell = tiling(
            &format!("/PaintType 1 {dictionary}"),
            "0 0 0 rg 0 0 100 100 re f",
        );
        let pdf = page(
            "/Pattern << /P 5 0 R >>",
            "/Pattern cs /P scn 0 0 100 100 re f",
            &[&cell],
        );
        let color = pixel(&render(&pdf, 1.0), 50, 50);
        assert!(
            expected.is_none_or(|expected| color == expected),
            "{dictionary}: {color:?}"
        );
    }
}

#[test]
fn cancels_while_a_pattern_is_drawn() {
    let cell = tiling(
        "/PaintType 1 /BBox [0 0 5 5] /XStep 5 /YStep 5",
        "0 0 3 3 re f",
    );
    let pdf = page(
        "/Pattern << /P 5 0 R >>",
        "/Pattern cs /P scn 0 0 100 100 re f",
        &[&cell],
    );
    let document = Document::open(pdf).unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(true);
    assert!(matches!(
        document.render_page(0, 1.0, Some(&cancel)),
        Err(Error::Cancelled)
    ));
    assert!(document.render_page(0, 1.0, None).is_ok());
}
