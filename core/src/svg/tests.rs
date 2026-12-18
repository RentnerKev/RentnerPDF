//! The converter's parsers and geometry (colocated, see 08 – Testing):
//! numbers, colors, transforms, path data and arcs, the CSS subset, and
//! drawings of small SVGs. Rendering through the public API is tested in
//! `tests/svg.rs`.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

use std::sync::LazyLock;

use super::color::{Color, parse_color};
use super::number::{Length, Scanner, Unit, parse_length, parse_numbers};
use super::path::{PathBuilder, bounds, parse_path_data};
use super::transform::{
    Matrix, TransformError, parse_origin, parse_transform, parse_transform_list,
};
use super::{Converted, Glyph, GlyphBudget, Rect, convert, convert_glyph};
use crate::cancel::CancelToken;
use crate::display::{
    FillRule, GradientKind, Paint, PathItem, Segment, TextItem, VectorClip, VectorOp, VectorPath,
};
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;
use crate::test_support::{NOTO_SANS_REGULAR_BOLD, font_registry};
use crate::text::{FontRegistry, RunCache, TextContext};

static FONTS: LazyLock<FontRegistry> = LazyLock::new(|| font_registry(NOTO_SANS_REGULAR_BOLD));

fn convert_with(markup: &str, limits: &Limits) -> Result<Converted, Error> {
    let (runs, cancel) = (RunCache::new(0), CancelToken::new());
    let text = TextContext {
        fonts: &FONTS,
        runs: &runs,
        limits,
        cancel: &cancel,
        progress: &crate::progress::NO_PROGRESS,
        hyphenation: None,
    };
    convert(markup.as_bytes(), text, limits.max_total_image_pixels)
}

fn svg(body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">{body}</svg>"#)
}

fn draw(body: &str) -> Converted {
    convert_with(&svg(body), &Limits::default()).expect("converts")
}

fn glyph_request() -> Glyph {
    Glyph {
        id: 2,
        em: (100.0, 100.0),
        color: [0.0, 0.0, 1.0],
    }
}

#[test]
fn opentype_svg_uses_only_the_named_glyph_element() {
    let markup = svg(r#"
        <g id="glyph1"><rect width="90" height="90" fill="red"/></g>
        <defs><g id="glyph2"><rect y="-30" width="20" height="20" fill="currentColor"/></g></defs>
    "#);
    let mut budget = GlyphBudget {
        elements: 40,
        pixels: 0,
    };
    let result = convert_glyph(
        markup.as_bytes(),
        glyph_request(),
        &Limits::default(),
        &CancelToken::new(),
        &mut budget,
    )
    .expect("convert selected glyph");
    let ink: Vec<_> = result
        .ops
        .iter()
        .filter_map(|op| match op {
            VectorOp::Path(path) => path.fill.as_ref().map(|fill| &fill.paint),
            _ => None,
        })
        .collect();
    assert_eq!(ink, [&Paint::Color([0.0, 0.0, 1.0])]);
    assert!(budget.elements < 40);
}

#[test]
fn opentype_svg_refuses_file_and_remote_references() {
    for url in [
        "file:///glyph-art.svg",
        "https://example.invalid/glyph-art.svg",
    ] {
        let markup = svg(&format!(r#"<g id="glyph2"><use href="{url}#shape"/></g>"#));
        let mut budget = GlyphBudget {
            elements: 40,
            pixels: 0,
        };
        let error = convert_glyph(
            markup.as_bytes(),
            glyph_request(),
            &Limits::default(),
            &CancelToken::new(),
            &mut budget,
        )
        .expect_err("external glyph reference");
        assert_eq!(error.code(), ErrorCode::UnsupportedImage);
        assert_eq!(error.message(), super::EXTERNAL_REFERENCE_WARNING);
    }
}

#[test]
fn hyperlinks_draw_their_content_and_load_nothing() {
    let links = draw(
        r#"<a href="https://example.com"><rect width="10" height="10"/></a>
        <a xlink:href="page.html" xmlns:xlink="http://www.w3.org/1999/xlink"><circle r="5"/></a>"#,
    );
    assert_eq!(paths(&links).len(), 2);
    assert!(links.warnings.is_empty(), "{:?}", links.warnings);
    // A resource inside a link is still an external reference.
    let resource =
        draw(r#"<a href="page.html"><use href="https://example.com/art.svg#shape"/></a>"#);
    assert_eq!(resource.warnings, [super::EXTERNAL_REFERENCE_WARNING]);
    // A link anywhere in an OpenType SVG document fails none of its glyphs.
    let markup = svg(r#"
        <g id="glyph1"><a href="https://example.com"><rect width="20" height="20"/></a></g>
        <g id="glyph2"><rect width="20" height="20"/></g>
    "#);
    for id in [1, 2] {
        let mut budget = GlyphBudget {
            elements: 40,
            pixels: 0,
        };
        let drawing = convert_glyph(
            markup.as_bytes(),
            Glyph {
                id,
                ..glyph_request()
            },
            &Limits::default(),
            &CancelToken::new(),
            &mut budget,
        )
        .expect("a link loads nothing");
        assert!(
            drawing.ops.iter().any(|op| matches!(op, VectorOp::Path(_))),
            "glyph{id}"
        );
    }
}

fn paths(converted: &Converted) -> Vec<&PathItem> {
    converted
        .drawing
        .ops
        .iter()
        .filter_map(|op| match op {
            VectorOp::Path(item) => Some(item),
            _ => None,
        })
        .collect()
}

fn texts(converted: &Converted) -> Vec<&TextItem> {
    converted
        .drawing
        .ops
        .iter()
        .filter_map(|op| match op {
            VectorOp::Text(item) => Some(item.as_ref()),
            _ => None,
        })
        .collect()
}

fn path_of(data: &str) -> VectorPath {
    let mut builder = PathBuilder::new(usize::MAX);
    parse_path_data(data, &mut builder).expect("within budget");
    builder.finish().unwrap_or_default()
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn numbers_follow_the_svg_grammar() {
    assert_eq!(parse_numbers("1.5.5-2e1,3"), [1.5, 0.5, -20.0, 3.0]);
    assert_eq!(parse_numbers("10. 20"), [10.0, 20.0]);
    assert_eq!(parse_numbers("1e400 2"), Vec::<f64>::new());
    let mut scanner = Scanner::new("2em");
    assert_eq!(scanner.length().map(|length| length.unit), Some(Unit::Em));
    assert_eq!(parse_length(" 50% ").map(|length| length.value), Some(50.0));
    assert_eq!(parse_length("."), None);
    assert_eq!(
        parse_length("12pt").map(|length| length.unit),
        Some(Unit::Pt)
    );
}

#[test]
fn colors_cover_css_notations() {
    let rgba = |text: &str| match parse_color(text) {
        Some(Color::Rgba(rgb, alpha)) => (rgb.map(|value| (value * 255.0).round() as u8), alpha),
        other => panic!("{text}: {other:?}"),
    };
    assert_eq!(rgba("#2563eb"), ([0x25, 0x63, 0xEB], 1.0));
    assert_eq!(rgba("#f0c"), ([0xFF, 0x00, 0xCC], 1.0));
    assert_eq!(rgba("#F0c8"), ([0xFF, 0x00, 0xCC], 136.0 / 255.0));
    assert_eq!(rgba("#ff000080").0, [255, 0, 0]);
    assert_eq!(rgba("rgb(100%, 0%, 50%)").0, [255, 0, 128]);
    assert_eq!(rgba("rgba(0 128 255 / 50%)"), ([0, 128, 255], 0.5));
    assert_eq!(rgba("rgb (0 128 255)"), ([0, 128, 255], 1.0));
    assert_eq!(rgba("hsl(120, 100%, 50%)").0, [0, 255, 0]);
    assert_eq!(rgba("RebeccaPurple").0, [102, 51, 153]);
    assert_eq!(rgba("transparent").1, 0.0);
    assert_eq!(parse_color("currentColor"), Some(Color::Current));
    assert_eq!(parse_color("nocolor"), None);
    assert_eq!(parse_color("#12345"), None);
}

#[test]
fn hsl_hues_take_every_angle_unit_in_any_case() {
    let rgb = |text: &str| match parse_color(text) {
        Some(Color::Rgba(rgb, _)) => rgb.map(|value| (value * 255.0).round() as u8),
        other => panic!("{text}: {other:?}"),
    };
    assert_eq!(rgb("hsl(120DEG, 100%, 50%)"), [0, 255, 0]);
    for cyan in [
        "hsl(0.5turn 100% 50%)",
        "hsl(200grad 100% 50%)",
        "hsl(3.14159265rad 100% 50%)",
        "hsla(0.5TURN, 100%, 50%, 1)",
    ] {
        assert_eq!(rgb(cyan), [0, 255, 255], "{cyan}");
    }
    assert_eq!(parse_color("hsl(120foo, 100%, 50%)"), None);
}

#[test]
fn transforms_compose_in_order() {
    let matrix = parse_transform("translate(10) scale(2, 3)").expect("valid");
    assert_eq!(matrix.apply(1.0, 1.0), (12.0, 3.0));
    let rotation = parse_transform("rotate(90, 10, 10)").expect("valid");
    let (x, y) = rotation.apply(20.0, 10.0);
    assert!((x - 10.0).abs() < 1e-12 && (y - 20.0).abs() < 1e-12);
    assert_eq!(
        parse_transform("matrix(1 0 0 1 5 6)"),
        Some(Matrix::translate(5.0, 6.0))
    );
    assert_eq!(parse_transform("rotate(1 2)"), None);
    assert_eq!(parse_transform("matrix(1 0 0 1 5 6 7)"), None);
    assert_eq!(parse_transform("skewX(90)"), None);
    assert_eq!(parse_transform("translate(1"), None);
}

#[test]
fn path_data_reads_every_command() {
    let path = path_of("M10 10 h10 v10 H5 V5 l1 1 L0 0 z m5 5 c1 1 2 2 3 3 s4 4 5 5 q1 1 2 2 t3 3");
    let kinds: String = path
        .segments
        .iter()
        .map(|segment| match segment {
            Segment::MoveTo(..) => 'M',
            Segment::LineTo(..) => 'L',
            Segment::QuadTo(..) => 'Q',
            Segment::CubicTo(..) => 'C',
            Segment::Close => 'Z',
        })
        .collect();
    assert_eq!(kinds, "MLLLLLLZMCCQQ");
    // `m` after `z` starts at the closed subpath's start.
    assert_eq!(path.segments[8], Segment::MoveTo(15.0, 15.0));
    // `s` reflects the last control point, `t` the last quadratic one.
    assert_eq!(
        path.segments[10],
        Segment::CubicTo(19.0, 19.0, 22.0, 22.0, 23.0, 23.0)
    );
    assert_eq!(path.segments[12], Segment::QuadTo(26.0, 26.0, 28.0, 28.0));
    // Implicit lines after a move; an error keeps what came before.
    assert_eq!(path_of("M0 0 10 10 20 0 L x 5").segments.len(), 3);
    assert!(
        path_of("L10 10").segments.is_empty(),
        "must start with a move"
    );
    // Runs of `Z` close once.
    assert_eq!(path_of("M0 0 L1 1 ZZZZ").segments.len(), 3);
}

#[test]
fn arcs_are_at_most_four_curves_on_the_ellipse() {
    // Flags need no separators.
    let compact = path_of("M0 0 a1 1 0 00 1 1");
    assert_eq!(compact.segments.len(), 2);
    for data in [
        "M0 50 A50 50 0 0 1 100 50",
        "M0 50 A50 50 0 1 1 100 50.01",
        "M50 0 A50 50 0 1 0 49.99 0",
        "M0 50 A10 10 0 0 0 100 50",
        "M0 50 A50 25 30 1 1 90 60",
    ] {
        let path = path_of(data);
        let curves = path
            .segments
            .iter()
            .filter(|segment| matches!(segment, Segment::CubicTo(..)))
            .count();
        assert!((1..=4).contains(&curves), "{data}: {curves}");
        let Some(Segment::CubicTo(.., x, y)) = path.segments.last() else {
            panic!("{data}: ends with a curve");
        };
        let end: Vec<f32> = data
            .split_whitespace()
            .rev()
            .take(2)
            .map(|value| value.parse().unwrap())
            .collect();
        assert!(
            close(*x, end[1]) && close(*y, end[0]),
            "{data}: ends at the end point"
        );
    }
    // A semicircle's curves stay on the circle (cubic error below 0.03 %).
    let path = path_of("M0 50 A50 50 0 0 1 100 50");
    let mut start = (0.0_f32, 50.0_f32);
    for segment in &path.segments[1..] {
        let Segment::CubicTo(x1, y1, x2, y2, x, y) = *segment else {
            panic!("curves only");
        };
        let mid_x = 0.125 * start.0 + 0.375 * x1 + 0.375 * x2 + 0.125 * x;
        let mid_y = 0.125 * start.1 + 0.375 * y1 + 0.375 * y2 + 0.125 * y;
        let radius = ((mid_x - 50.0).powi(2) + (mid_y - 50.0).powi(2)).sqrt();
        assert!((radius - 50.0).abs() < 0.02, "radius {radius}");
        assert!(mid_y < 50.0, "the positive sweep goes through the top");
        start = (x, y);
    }
    // Zero radii draw a line; huge ones stay finite or drop the path.
    assert_eq!(
        path_of("M0 0 A0 5 0 0 1 10 0").segments[1],
        Segment::LineTo(10.0, 0.0)
    );
    assert!(path_of("M0 0 A1 1 0 1 0 1e60 0").segments.len() <= 1);
}

#[test]
fn bounds_include_curve_extrema() {
    let mut builder = PathBuilder::new(usize::MAX);
    super::path::ellipse(&mut builder, (50.0, 40.0), (30.0, 20.0)).unwrap();
    let Rect {
        x,
        y,
        width,
        height,
    } = bounds(&builder.finish().unwrap()).unwrap();
    assert!((x - 20.0).abs() < 1e-4 && (y - 20.0).abs() < 1e-4);
    assert!((width - 60.0).abs() < 1e-4 && (height - 40.0).abs() < 1e-4);
    // A curve whose control points stick out.
    let Rect { y, height, .. } = bounds(&path_of("M0 0 C0 -40 100 -40 100 0")).unwrap();
    assert!((y + 30.0).abs() < 1e-4 && (height - 30.0).abs() < 1e-4);
}

#[test]
fn the_cascade_orders_attributes_sheets_and_style() {
    let converted = draw(
        r##"<style>
            rect { fill: red }
            .a { fill: green }
            #b { fill: blue }
            g > .c { fill: yellow }
            g .d { fill: purple !important }
            @media print { rect { fill: black } }
            rect:hover, .e { fill: orange }
            .a.e { fill: cyan }
        </style>
        <rect width="1" height="1" fill="black"/>
        <rect class="a" width="1" height="1"/>
        <rect class="a" id="b" width="1" height="1"/>
        <g><g><rect class="c" width="1" height="1"/></g></g>
        <g><rect class="d" width="1" height="1" style="fill: black"/></g>
        <rect class="a" width="1" height="1" style="fill:#000"/>
        <rect class="e" width="1" height="1"/>
        <rect class="a&#x9;e a" width="1" height="1"/>
        <rect class="a" width="1" height="1"/>"##,
    );
    let colors: Vec<[u8; 3]> = paths(&converted)
        .iter()
        .map(|item| match &item.fill.as_ref().expect("filled").paint {
            Paint::Color(rgb) => rgb.map(|value| (value * 255.0).round() as u8),
            Paint::Gradient(_) => panic!("solid"),
        })
        .collect();
    assert_eq!(
        colors,
        [
            [255, 0, 0],
            [0, 128, 0],
            [0, 0, 255],
            [255, 255, 0],
            [128, 0, 128],
            [0, 0, 0],
            [255, 165, 0],
            [0, 255, 255],
            [0, 128, 0],
        ]
    );
    assert!(
        converted
            .warnings
            .iter()
            .any(|message| message.contains("CSS")),
        "{:?}",
        converted.warnings
    );
}

#[test]
fn css_property_names_and_keywords_ignore_ascii_case() {
    let converted = draw(
        r#"<style>.s { STROKE: Blue; Stroke-Width: 2 }</style>
        <rect width="1" height="1" style="FILL:red"/>
        <rect width="1" height="1" fill="NONE" stroke="black"/>
        <g style="Display:NONE"><rect width="1" height="1"/></g>
        <rect width="1" height="1" style="visibility: Hidden"/>
        <line x2="10" stroke="black" stroke-linecap="Round"/>
        <g fill="green"><rect class="s" width="1" height="1" fill="red" style="fill: INHERIT"/></g>
        <rect width="1" height="1" FILL="red"/>"#,
    );
    let items = paths(&converted);
    assert_eq!(items.len(), 5);
    let fill = |item: &PathItem| item.fill.as_ref().map(|fill| fill.paint.clone());
    assert_eq!(fill(items[0]), Some(Paint::Color([1.0, 0.0, 0.0])));
    assert_eq!(fill(items[1]), None);
    assert_eq!(
        items[2].stroke.as_ref().map(|stroke| stroke.cap),
        Some(crate::display::LineCap::Round)
    );
    assert_eq!(
        fill(items[3]),
        Some(Paint::Color([0.0, 128.0 / 255.0, 0.0]))
    );
    let stroke = items[3].stroke.as_ref().expect("stroked");
    assert_eq!(
        (&stroke.paint, stroke.width),
        (&Paint::Color([0.0, 0.0, 1.0]), 2.0)
    );
    // XML attribute names stay case-sensitive.
    assert_eq!(fill(items[4]), Some(Paint::Color([0.0; 3])));
}

#[test]
fn declarations_preserve_svg_delimiters() {
    let declarations = super::css::declarations(
        r#"font-family: "A\";B"; fill: [x; stroke: cyan; color: rgb(1;2)"#,
    );
    let pairs: Vec<_> = declarations
        .iter()
        .map(|decl| (decl.name, decl.value))
        .collect();
    assert_eq!(
        pairs,
        [
            ("font-family", r#""A\";B""#),
            ("fill", "[x"),
            ("stroke", "cyan"),
            ("color", "rgb(1;2)"),
        ],
    );
}

#[test]
fn comments_do_not_start_inside_css_strings() {
    use super::css::strip_comments;
    assert_eq!(
        strip_comments(r#"text { font-family: "a/*b" } rect { fill: red } /* x */"#),
        r#"text { font-family: "a/*b" } rect { fill: red }  "#,
    );
    assert_eq!(
        strip_comments(r"a { b: 'x\'/*' } /* c */ d"),
        r"a { b: 'x\'/*' }   d",
    );
    // An unterminated string ends with its line.
    assert_eq!(strip_comments("a { b: \"x\n/* c */ }"), "a { b: \"x\n  }");
    let converted = draw(
        r#"<style>text { font-family: "a/*b" } rect { fill: red } /* x */</style>
        <rect width="1" height="1"/>
        <rect width="1" height="1" style='font-family: "a/*b"; fill: blue'/>"#,
    );
    let fills: Vec<_> = paths(&converted)
        .iter()
        .map(|item| item.fill.as_ref().map(|fill| fill.paint.clone()))
        .collect();
    assert_eq!(
        fills,
        [
            Some(Paint::Color([1.0, 0.0, 0.0])),
            Some(Paint::Color([0.0, 0.0, 1.0])),
        ]
    );
}

#[test]
fn the_font_shorthand_is_reported_instead_of_dropped() {
    for body in [
        r#"<text style="font: 10px 'DejaVu Sans'; text-anchor: middle">Ab</text>"#,
        r#"<style>.label { font: bold 10px sans-serif }</style><text class="label">Ab</text>"#,
        r#"<g style="font: italic 10px serif"><text>Ab</text></g>"#,
    ] {
        let converted = draw(body);
        assert!(!texts(&converted).is_empty(), "{body}");
        assert_eq!(
            converted.warnings.len(),
            1,
            "{body}: {:?}",
            converted.warnings
        );
        assert!(
            converted.warnings[0].contains("font shorthand"),
            "{body}: {:?}",
            converted.warnings
        );
    }
    // The longhands apply without a warning; `font` is no presentation
    // attribute, so the attribute has no effect to report.
    let longhands = draw(
        r#"<text style="font-size: 10px; font-family: sans-serif" font="10px serif">Ab</text>"#,
    );
    assert!(longhands.warnings.is_empty(), "{:?}", longhands.warnings);
}

#[test]
fn inheritance_and_relative_units() {
    let converted = draw(
        r#"<g fill="none" stroke="blue" stroke-width="2" font-size="20">
            <rect width="10" height="10" stroke-width="0.5em"/>
            <rect width="10" height="10" fill="inherit" stroke="inherit" style="stroke-width: 50%"/>
            <rect width="10" height="10" color="red" fill="currentColor"/>
        </g>"#,
    );
    let items = paths(&converted);
    assert!(items[0].fill.is_none());
    assert_eq!(
        items[0].stroke.as_ref().map(|stroke| stroke.width),
        Some(10.0)
    );
    // 50 % of the normalized diagonal of a 100 × 100 viewport.
    assert_eq!(
        items[1].stroke.as_ref().map(|stroke| stroke.width),
        Some(50.0)
    );
    assert_eq!(
        items[2].fill.as_ref().map(|fill| fill.paint.clone()),
        Some(Paint::Color([1.0, 0.0, 0.0]))
    );
}

#[test]
fn use_and_symbol_establish_viewports() {
    let converted = draw(
        r##"<defs>
            <symbol id="s" viewBox="0 0 10 10"><rect width="10" height="10"/></symbol>
            <rect id="r" width="4" height="4"/>
        </defs>
        <use href="#s" x="20" y="30" width="50" height="50"/>
        <use xlink:href="#r" x="1" xmlns:xlink="http://www.w3.org/1999/xlink"/>
        <symbol id="unused"><rect width="1" height="1"/></symbol>"##,
    );
    assert_eq!(
        paths(&converted).len(),
        2,
        "the unused symbol draws nothing"
    );
    let transforms: Vec<[f32; 6]> = converted
        .drawing
        .ops
        .iter()
        .filter_map(|op| match op {
            VectorOp::PushTransform(affine) => Some(affine.0),
            _ => None,
        })
        .collect();
    assert_eq!(
        transforms,
        [
            [1.0, 0.0, 0.0, 1.0, 20.0, 30.0],
            [5.0, 0.0, 0.0, 5.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        ]
    );
    let pushes = converted
        .drawing
        .ops
        .iter()
        .filter(|op| {
            !matches!(
                op,
                VectorOp::Pop | VectorOp::Path(_) | VectorOp::Text(_) | VectorOp::Image(_)
            )
        })
        .count();
    let pops = converted
        .drawing
        .ops
        .iter()
        .filter(|op| matches!(op, VectorOp::Pop))
        .count();
    assert_eq!(pushes, pops, "balanced");
}

#[test]
fn bare_attributes_win_over_namespaced_ones_with_the_same_name() {
    let converted = draw(
        r##"<defs>
            <rect id="old" width="1" height="1" fill="red"/>
            <rect id="new" width="1" height="1" fill="blue"/>
        </defs>
        <use xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="#old" href="#new"/>
        <rect xmlns:foo="urn:foo" foo:width="5" width="100" height="10"/>
        <use xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="#new"/>"##,
    );
    let items = paths(&converted);
    let blue = Some(Paint::Color([0.0, 0.0, 1.0]));
    let fill = |item: &PathItem| item.fill.as_ref().map(|fill| fill.paint.clone());
    assert_eq!(fill(items[0]), blue);
    let Rect { width, .. } = bounds(&items[1].path).expect("a rectangle");
    assert!(
        (width - 100.0).abs() < 1e-6,
        "drew a {width} wide rectangle"
    );
    // `xlink:href` alone still references.
    assert_eq!(fill(items[2]), blue);
}

#[test]
fn dash_arrays_repeat_and_negative_offsets_wrap_into_the_cycle() {
    let converted = draw(
        r#"<path d="M1 1L12 12" stroke="black" stroke-dasharray="2 3 4" stroke-dashoffset="-2"/>"#,
    );
    let items = paths(&converted);
    let dash = items[0]
        .stroke
        .as_ref()
        .and_then(|stroke| stroke.dash.as_ref());
    assert_eq!(dash, Some(&(vec![2.0, 3.0, 4.0, 2.0, 3.0, 4.0], 16.0)));
}

#[test]
fn root_transform_wraps_the_view_box_mapping() {
    let markup = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"
                         viewBox="0 0 20 20" transform="translate(2 3)">
                         <rect width="1" height="1"/></svg>"#;
    let converted = convert_with(markup, &Limits::default()).expect("SVG");
    let transforms: Vec<_> = converted
        .drawing
        .ops
        .iter()
        .filter_map(|op| match op {
            VectorOp::PushTransform(affine) => Some(affine.0),
            _ => None,
        })
        .collect();
    assert_eq!(
        transforms,
        [
            [1.0, 0.0, 0.0, 1.0, 2.0, 3.0],
            [5.0, 0.0, 0.0, 5.0, 0.0, 0.0],
        ]
    );
}

#[test]
fn gradients_resolve_units_and_references() {
    let converted = draw(
        r##"<defs>
            <linearGradient id="base" x2="0" y2="1"><stop offset="0" stop-color="red"/><stop offset="50%" stop-color="blue" stop-opacity="0.5"/></linearGradient>
            <linearGradient id="user" href="#base" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="100" y2="0" spreadMethod="reflect"/>
            <radialGradient id="radial"><stop offset="0.2"/><stop offset="0.1" stop-color="white"/></radialGradient>
            <linearGradient id="single"><stop stop-color="lime"/></linearGradient>
        </defs>
        <rect x="10" y="20" width="30" height="40" fill="url(#base)"/>
        <rect width="10" height="10" fill="url(#user)"/>
        <circle cx="50" cy="50" r="10" fill="url(#radial)"/>
        <rect width="10" height="10" fill="url(#single)"/>
        <rect width="10" height="10" fill="url(#missing) green"/>
        <line x2="10" stroke="url(#base)"/>"##,
    );
    let items = paths(&converted);
    let gradient = |index: usize| match &items[index].fill.as_ref().expect("filled").paint {
        Paint::Gradient(gradient) => gradient.clone(),
        Paint::Color(_) => panic!("gradient"),
    };
    let base = gradient(0);
    assert_eq!(base.transform.0, [30.0, 0.0, 0.0, 40.0, 10.0, 20.0]);
    assert_eq!(
        base.kind,
        GradientKind::Linear {
            x1: 0.0,
            y1: 0.0,
            x2: 0.0,
            y2: 1.0
        }
    );
    assert_eq!(base.stops[1].opacity, 0.5);
    let user = gradient(1);
    assert_eq!(user.transform.0, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    assert_eq!(user.stops.len(), 2, "stops from the referenced gradient");
    assert_eq!(user.spread, crate::display::Spread::Reflect);
    let radial = gradient(2);
    assert!(matches!(radial.kind, GradientKind::Radial { r, .. } if r == 0.5));
    assert_eq!(radial.stops[1].offset, 0.2, "offsets never decrease");
    assert_eq!(
        items[3].fill.as_ref().map(|fill| fill.paint.clone()),
        Some(Paint::Color([0.0, 1.0, 0.0]))
    );
    assert_eq!(
        items[4].fill.as_ref().map(|fill| fill.paint.clone()),
        Some(Paint::Color([0.0, 128.0 / 255.0, 0.0])),
        "the fallback color"
    );
    // A horizontal line has no height: an `objectBoundingBox` gradient
    // paints nothing.
    assert!(items[5].stroke.is_none());
}

#[test]
fn clip_paths_are_pdf_clips_or_masks() {
    let converted = draw(
        r##"<defs>
            <clipPath id="simple"><rect width="50" height="50"/></clipPath>
            <clipPath id="evenodd"><rect width="50" height="50" clip-rule="evenodd"/><rect x="25" width="50" height="50" clip-rule="evenodd"/></clipPath>
            <clipPath id="box" clipPathUnits="objectBoundingBox"><rect width="0.5" height="1"/></clipPath>
        </defs>
        <rect width="100" height="100" clip-path="url(#simple)"/>
        <rect width="100" height="100" clip-path="url(#evenodd)"/>
        <rect x="10" width="80" height="100" clip-path="url(#box)"/>
        <line x2="100" stroke="black" clip-path="url(#box)"/>
        <rect width="10" height="10" clip-path="url(#nothing)"/>"##,
    );
    let clips: Vec<&VectorClip> = converted
        .drawing
        .ops
        .iter()
        .filter_map(|op| match op {
            VectorOp::PushClip(clip) => Some(clip),
            _ => None,
        })
        .collect();
    assert_eq!(clips.len(), 3);
    assert!(
        matches!(clips[0], VectorClip::Path(path, FillRule::NonZero) if path.segments.len() == 5)
    );
    assert!(matches!(clips[1], VectorClip::Mask(_)));
    let VectorClip::Path(path, _) = clips[2] else {
        panic!("a rectangle");
    };
    assert_eq!(
        path.segments[1],
        Segment::LineTo(50.0, 0.0),
        "half of the box"
    );
    // The line has no area to clip against, so it is hidden; the missing
    // clip path is ignored.
    assert_eq!(paths(&converted).len(), 4);
}

#[test]
fn clip_regions_union_the_silhouettes_and_use_the_instanced_bounds() {
    let converted = draw(
        r##"<defs>
            <clipPath id="union"><rect width="10" height="10"/>
                <rect width="10" height="10" transform="translate(10 0) scale(-1 1)"/>
            </clipPath>
            <clipPath id="box" clipPathUnits="objectBoundingBox" transform="translate(.1 0)">
                <rect width="50%" height="100%"/>
            </clipPath>
            <rect id="tile" x="10%" width="25%" height="20"/>
        </defs>
        <rect width="20" height="20" clip-path="url(#union)"/>
        <g clip-path="url(#box)"><use href="#tile" x="10"/><rect x="50%" width="25%" height="20"/></g>"##,
    );
    let clips: Vec<&VectorClip> = converted
        .drawing
        .ops
        .iter()
        .filter_map(|op| match op {
            VectorOp::PushClip(clip) => Some(clip),
            _ => None,
        })
        .collect();
    assert!(
        matches!(clips[0], VectorClip::Mask(drawing) if drawing.ops.iter().filter(|op| matches!(op, VectorOp::Path(_))).count() == 2)
    );
    let VectorClip::Path(path, _) = clips[1] else {
        panic!("box clip")
    };
    assert_eq!(path.segments[0], Segment::MoveTo(25.5, 0.0));
    assert_eq!(path.segments[1], Segment::LineTo(53.0, 0.0));
    assert_eq!(paths(&converted).len(), 3);
}

/// `fixtures/images/<name>` as a percent-encoded `data:` URL.
fn png_data_url(name: &str) -> String {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../fixtures/images")
        .join(name);
    let bytes = std::fs::read(path).expect("fixture image");
    let encoded: String = bytes.iter().map(|byte| format!("%{byte:02X}")).collect();
    format!("data:image/png,{encoded}")
}

#[test]
fn hidden_images_count_toward_the_bounds_of_a_clipped_group() {
    let converted = draw(&format!(
        r##"<defs><clipPath id="half" clipPathUnits="objectBoundingBox"><rect width="0.5" height="1"/></clipPath></defs>
        <g clip-path="url(#half)">
            <image visibility="hidden" width="40" height="40" href="{}"/>
            <rect x="40" width="40" height="40"/>
        </g>"##,
        png_data_url("rgb.png")
    ));
    let clip = converted
        .drawing
        .ops
        .iter()
        .find_map(|op| match op {
            VectorOp::PushClip(VectorClip::Path(path, _)) => Some(path),
            _ => None,
        })
        .expect("a clip rectangle");
    assert_eq!(clip.segments[0], Segment::MoveTo(0.0, 0.0));
    assert_eq!(clip.segments[1], Segment::LineTo(40.0, 0.0));
    // The image itself stays hidden.
    assert!(
        !converted
            .drawing
            .ops
            .iter()
            .any(|op| matches!(op, VectorOp::Image(_)))
    );
    assert_eq!(paths(&converted).len(), 1);
}

#[test]
fn text_is_shaped_and_anchored() {
    let converted = draw(
        r#"<text x="50" y="20" font-size="10">Ab<tspan font-weight="bold"> cd </tspan>e</text>
        <text x="50" y="40" font-size="10" text-anchor="middle">Ab cd e</text>
        <text x="50" y="60" font-size="10" text-anchor="end">Ab cd e</text>
        <text x="0" y="80">
            spaced     out
        </text>"#,
    );
    let items = texts(&converted);
    let line = |baseline: f32| -> Vec<&TextItem> {
        items
            .iter()
            .copied()
            .filter(|item| item.baseline == baseline)
            .collect()
    };
    let start = line(20.0);
    let text: String = start.iter().map(|item| item.text.as_str()).collect();
    assert_eq!(text, "Ab cd e");
    assert!(start[0].x == 50.0 && start[1].x > start[0].x && start[2].x > start[1].x);
    let width = |runs: &[&TextItem]| {
        let last = runs.last().expect("runs");
        let advance: f32 = last.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * last.size;
        last.x + advance - runs[0].x
    };
    let middle = line(40.0);
    let end = line(60.0);
    assert!(close(middle[0].x, 50.0 - width(&middle) / 2.0));
    assert!(close(end[0].x + width(&end), 50.0));
    // White space collapses and is trimmed.
    assert_eq!(line(80.0)[0].text, "spaced out");
}

#[test]
fn anchors_include_the_dx_that_starts_a_chunk() {
    // SVG 2 applies `dx` before anchoring, so the anchor point is x + dx.
    // A `dx` later in the chunk widens it.
    let converted = draw(
        r#"<text x="50" dx="10" y="20" text-anchor="end">Ab cd</text>
        <text x="50" dx="10" y="40" text-anchor="middle">Ab cd</text>
        <text x="50" dx="10" y="60">Ab cd</text>
        <text y="80" text-anchor="end"><tspan x="50" dx="10">Ab</tspan><tspan dx="5"> cd</tspan></text>"#,
    );
    let items = texts(&converted);
    let line = |baseline: f32| -> Vec<&TextItem> {
        items
            .iter()
            .copied()
            .filter(|item| item.baseline == baseline)
            .collect()
    };
    let end = |runs: &[&TextItem]| {
        let last = runs.last().expect("runs");
        last.x + last.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * last.size
    };
    let anchored = line(20.0);
    assert!(close(end(&anchored), 60.0), "ends at {}", end(&anchored));
    let middle = line(40.0);
    let center = (middle[0].x + end(&middle)) / 2.0;
    assert!(close(center, 60.0), "centered at {center}");
    assert!(close(line(60.0)[0].x, 60.0));
    let spans = line(80.0);
    assert!(close(end(&spans), 60.0), "ends at {}", end(&spans));
    assert!(spans[1].x > end(&spans[..1]) + 4.0, "the inner dx stays");
}

#[test]
fn nested_positions_resolve_per_attribute() {
    // SVG 2: the innermost element's value applies per attribute, and an
    // absolute position keeps the shift of an outer element.
    let converted = draw(
        r#"<text x="10" dx="5" y="20"><tspan dx="3">A</tspan></text>
        <text dx="5" y="40"><tspan x="30">A</tspan></text>
        <text x="10" y="60" dy="4"><tspan dy="2">A</tspan></text>
        <text x="10" dy="5" y="80"><tspan y="70">A</tspan></text>"#,
    );
    let positions: Vec<(f32, f32)> = texts(&converted)
        .iter()
        .map(|item| (item.x, item.baseline))
        .collect();
    assert_eq!(
        positions,
        [(13.0, 20.0), (35.0, 40.0), (10.0, 62.0), (10.0, 75.0)]
    );
}

#[test]
fn letter_spacing_in_em_uses_the_elements_own_font_size() {
    // Each line should be 20 units of spacing per letter at size 40.
    let converted = draw(
        r#"<style>.large { font-size: 40px }</style>
        <text y="10" font-size="40" letter-spacing="20">AB</text>
        <text y="20" letter-spacing="0.5em" font-size="40">AB</text>
        <text y="30" style="letter-spacing: .5em; font-size: 40px">AB</text>
        <text y="40" letter-spacing="0.5em" style="font-size: 40px">AB</text>
        <text y="50" class="large" letter-spacing="1ex">AB</text>
        <g font-size="20" letter-spacing="1em"><text y="60" font-size="40">AB</text></g>
        <g letter-spacing="20"><text y="70" font-size="40" letter-spacing="1em" style="letter-spacing: inherit">AB</text></g>
        <text y="80" font-size="40">AB</text>"#,
    );
    let items = texts(&converted);
    let width = |baseline: f32| {
        let line: Vec<_> = items
            .iter()
            .filter(|item| item.baseline == baseline)
            .collect();
        let (first, last) = (line.first().expect("text"), line.last().expect("text"));
        let advance: f32 = last.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * last.size;
        last.x + advance - first.x
    };
    let spaced = width(10.0);
    assert!(spaced > width(80.0) + 30.0, "the reference is spaced");
    for baseline in [20.0, 30.0, 40.0, 50.0, 60.0, 70.0] {
        assert!(
            close(width(baseline), spaced),
            "line at {baseline}: {} instead of {spaced}",
            width(baseline)
        );
    }
}

#[test]
fn inherit_replaces_earlier_declarations_of_every_property() {
    let converted = draw(
        r##"<text x="0" y="20" white-space="pre" style="white-space: inherit">a   b</text>
        <path d="M0 0 L10 10" stroke="black" marker-end="url(#m)" style="marker-end: inherit"/>
        <rect width="1" height="1" mask="url(#k)" style="mask: inherit"/>
        <rect width="1" height="1" filter="url(#f)" style="filter: inherit"/>"##,
    );
    let text: String = texts(&converted)
        .iter()
        .map(|item| item.text.as_str())
        .collect();
    assert_eq!(text, "a b");
    assert_eq!(paths(&converted).len(), 3);
    assert!(converted.warnings.is_empty(), "{:?}", converted.warnings);
}

#[test]
fn white_space_declarations_override_xml_space() {
    let converted = draw(
        r#"<text x="0" y="20" xml:space="preserve" style="white-space: normal">  a   b </text>
        <text x="0" y="40" xml:space="default" white-space="pre">a   b</text>
        <text x="0" y="60" xml:space="preserve">a   b</text>"#,
    );
    let line = |baseline: f32| -> String {
        texts(&converted)
            .iter()
            .filter(|item| item.baseline == baseline)
            .map(|item| item.text.as_str())
            .collect()
    };
    assert_eq!(line(20.0), "a b");
    assert_eq!(line(40.0), "a   b");
    assert_eq!(line(60.0), "a   b");
}

#[test]
fn svg_1_1_vertical_writing_modes_are_vertical_rl() {
    let layout = |mode: &str| {
        let converted = draw(&format!(
            r#"<text x="50" y="10" writing-mode="{mode}">漢字</text>"#
        ));
        let items: Vec<_> = texts(&converted)
            .iter()
            .map(|item| {
                let offsets: Vec<f32> = item.glyphs.iter().map(|glyph| glyph.y_offset).collect();
                (item.x, item.baseline, offsets)
            })
            .collect();
        (items, converted.warnings)
    };
    let vertical = layout("vertical-rl");
    assert!(vertical.1.is_empty(), "{:?}", vertical.1);
    for mode in ["tb-rl", "tb"] {
        assert_eq!(layout(mode), vertical, "{mode}");
    }
}

#[test]
fn svg_text_is_left_to_right_unless_its_direction_says_otherwise() {
    // The text of the leftmost run.
    let leftmost = |body: &str| {
        let converted = draw(body);
        texts(&converted)
            .into_iter()
            .filter(|item| !item.text.trim().is_empty())
            .min_by(|a, b| a.x.total_cmp(&b.x))
            .map(|item| item.text.trim().to_owned())
            .expect("text")
    };
    let hebrew = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";
    // `direction: ltr` is the initial value, as in browsers.
    assert_eq!(
        leftmost(&format!(r#"<text x="10" y="20">{hebrew} abc</text>"#)),
        hebrew
    );
    for rtl in [
        format!(r#"<text x="10" y="20" direction="rtl">{hebrew} abc</text>"#),
        format!(r#"<g style="direction: rtl"><text x="10" y="20">{hebrew} abc</text></g>"#),
    ] {
        assert_eq!(leftmost(&rtl), "abc", "{rtl}");
    }
}

#[test]
fn span_opacity_groups_follow_the_text_tree() {
    let converted = draw(
        r#"<text x="10" y="20">A<tspan opacity=".5">B<tspan opacity=".25">C</tspan>D</tspan><tspan x="90"/>E</text>"#,
    );
    let ops: Vec<_> = converted
        .drawing
        .ops
        .iter()
        .map(|op| match op {
            VectorOp::Text(text) => text.text.as_str(),
            VectorOp::PushOpacity(value) if *value == 0.5 => "half",
            VectorOp::PushOpacity(value) if *value == 0.25 => "quarter",
            VectorOp::Pop => "end",
            _ => panic!("unexpected operation"),
        })
        .collect();
    assert_eq!(
        ops,
        ["A", "half", "B", "quarter", "C", "end", "D", "end", "E"]
    );
    assert!(texts(&converted).last().unwrap().x < 90.0);
}

/// The transforms a drawing pushes, in order.
fn pushed_transforms(converted: &Converted) -> Vec<[f32; 6]> {
    converted
        .drawing
        .ops
        .iter()
        .filter_map(|op| match op {
            VectorOp::PushTransform(affine) => Some(affine.0),
            _ => None,
        })
        .collect()
}

#[test]
fn css_transforms_take_units_and_the_attribute_syntax() {
    let close = |a: Option<Matrix>, b: Matrix| {
        let a = a.expect("valid");
        [
            a.a - b.a,
            a.b - b.b,
            a.c - b.c,
            a.d - b.d,
            a.e - b.e,
            a.f - b.f,
        ]
        .iter()
        .all(|delta| delta.abs() < 1e-9)
    };
    let quarter = parse_transform("rotate(90)").expect("valid");
    for turn in [
        "rotate(90deg)",
        "rotate(0.25turn)",
        "rotate(100grad)",
        "rotateZ(90deg)",
    ] {
        assert!(close(parse_transform(turn), quarter), "{turn}");
    }
    assert!(close(
        parse_transform("rotate(1.5707963267948966rad)"),
        quarter
    ));
    assert_eq!(
        parse_transform("translateX(10px) translateY(3pt)"),
        Some(Matrix::translate(10.0, 4.0))
    );
    assert_eq!(
        parse_transform("translate(10px, 3pt) scale(50%, 2)"),
        Some(Matrix::new(0.5, 0.0, 0.0, 2.0, 10.0, 4.0))
    );
    assert!(close(
        parse_transform("skew(45deg)"),
        Matrix::new(1.0, 0.0, 1.0, 1.0, 0.0, 0.0)
    ));
    assert!(close(
        parse_transform("skew(0, 45deg)"),
        Matrix::new(1.0, 1.0, 0.0, 1.0, 0.0, 0.0)
    ));
    // Relative lengths wait for the element's font size and viewport.
    assert_eq!(parse_transform("translate(1em)"), None);
    assert!(parse_transform_list("translate(1em, 10%)").is_ok());
    assert!(parse_transform_list("none").is_ok_and(|list| list.is_none()));
    assert_eq!(
        parse_transform_list("rotateX(10deg)"),
        Err(TransformError::ThreeD)
    );
    for invalid in [
        "rotate(10px)",
        "translate(10deg)",
        "scale(2px)",
        "matrix(1 0 0 1 5px 6)",
    ] {
        assert_eq!(
            parse_transform_list(invalid),
            Err(TransformError::Invalid),
            "{invalid}"
        );
    }
}

#[test]
fn transform_origins_follow_css_keyword_order() {
    let percent = |x: f64, y: f64| Some((Length::percent(x), Length::percent(y)));
    assert_eq!(parse_origin("center"), percent(50.0, 50.0));
    assert_eq!(parse_origin("top"), percent(50.0, 0.0));
    assert_eq!(parse_origin("top left"), percent(0.0, 0.0));
    assert_eq!(parse_origin("right center"), percent(100.0, 50.0));
    assert_eq!(
        parse_origin("10px bottom 0"),
        Some((
            Length {
                value: 10.0,
                unit: Unit::Px
            },
            Length::percent(100.0)
        ))
    );
    for invalid in ["top 10px", "left right", "1 2 3%", "1 2 3 4", ""] {
        assert_eq!(parse_origin(invalid), None, "{invalid}");
    }
}

#[test]
fn css_transforms_replace_the_attribute_in_the_cascade() {
    let converted = draw(
        r##"<style>.turn { transform: rotate(90deg); transform-origin: 10px 10px }</style>
        <defs><clipPath id="c" style="transform: translateX(5px)"><rect width="10" height="10"/></clipPath></defs>
        <rect class="turn" width="10" height="10" transform="translate(50 0)"/>
        <rect width="10" height="10" transform="translate(50 0)" style="transform: translate(1em, 10%)"/>
        <rect width="10" height="10" transform="scale(2)" style="transform: none"/>
        <rect width="10" height="10" style="transform: scale(2); transform-origin: center"/>
        <rect width="10" height="10" transform="translate(5 5)" style="transform: rotateY(30deg)"/>
        <rect width="10" height="10" style="transform-box: fill-box"/>
        <rect width="20" height="20" clip-path="url(#c)"/>"##,
    );
    assert_eq!(
        pushed_transforms(&converted),
        [
            // The rule wins over the attribute and turns about its origin.
            [0.0, 1.0, -1.0, 0.0, 20.0, 0.0],
            // `1em` of the default font size, 10 % of the viewport height.
            [1.0, 0.0, 0.0, 1.0, 12.0, 10.0],
            // `none` removed the attribute's scale; `center` is the
            // viewport's center (`transform-box: view-box`).
            [2.0, 0.0, 0.0, 2.0, -50.0, -50.0],
            // A 3D transform is ignored, so the attribute stays.
            [1.0, 0.0, 0.0, 1.0, 5.0, 5.0],
        ]
    );
    let clip = converted.drawing.ops.iter().find_map(|op| match op {
        VectorOp::PushClip(VectorClip::Path(path, _)) => Some(path),
        _ => None,
    });
    assert_eq!(
        clip.map(|path| path.segments[0]),
        Some(Segment::MoveTo(5.0, 0.0)),
        "the clip path's own transform"
    );
    for feature in ["3D transforms", "transform-box"] {
        assert!(
            converted
                .warnings
                .iter()
                .any(|warning| warning.contains(feature)),
            "{feature}: {:?}",
            converted.warnings
        );
    }
}

#[test]
fn root_css_transform_replaces_its_attribute() {
    let markup = r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"
                         transform="translate(9 9)" style="transform: translate(2px, 3px)">
                         <rect width="1" height="1"/></svg>"#;
    let converted = convert_with(markup, &Limits::default()).expect("SVG");
    assert_eq!(
        pushed_transforms(&converted),
        [[1.0, 0.0, 0.0, 1.0, 2.0, 3.0]]
    );
}

#[test]
fn unsupported_features_warn_once_each() {
    let converted = draw(
        r##"<defs><filter id="f"/><mask id="m"/><pattern id="p"/></defs>
        <rect width="1" height="1" filter="url(#f)"/>
        <rect width="1" height="1" filter="url(#f)"/>
        <rect width="1" height="1" mask="url(#m)" fill="url(#p) red"/>
        <foreignObject width="10" height="10"/>
        <animate attributeName="x"/>
        <image href="https://example.com/a.png" width="1" height="1"/>
        <text><textPath href="#x">on a path</textPath></text>"##,
    );
    assert_eq!(converted.warnings.len(), 7, "{:#?}", converted.warnings);
    // The pattern's fallback paints.
    assert_eq!(paths(&converted).len(), 3);
}

#[test]
fn limits_bound_segments_text_and_sizes() {
    let limits = Limits {
        max_svg_elements: 10,
        ..Limits::default()
    };
    let long_path = format!(r#"<path d="M0 0{}"/>"#, " L1 1".repeat(400));
    let error = convert_with(&svg(&long_path), &limits).expect_err("segments");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    let limits = Limits {
        max_text_bytes: 8,
        ..Limits::default()
    };
    let error = convert_with(&svg("<text>123456789</text>"), &limits).expect_err("text");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    // The natural size: from `width` and the `viewBox`'s aspect ratio.
    let converted = convert_with(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1in" viewBox="0 0 40 20"/>"#,
        &Limits::default(),
    )
    .expect("size");
    assert_eq!((converted.width, converted.height), (96.0, 48.0));
}

#[test]
fn measuring_clipped_groups_does_not_charge_the_drawing_budgets() {
    let markup = |units: &str, depth: usize| {
        svg(&format!(
            r##"<defs><clipPath id="box" clipPathUnits="{units}"><rect width="1" height="1"/></clipPath></defs>
            {}{}<text>1234567</text>{}"##,
            r##"<g clip-path="url(#box)">"##.repeat(depth),
            r#"<rect width="10" height="10"/>"#.repeat(6),
            "</g>".repeat(depth),
        ))
    };
    let limits = |max_svg_elements| Limits {
        max_svg_elements,
        max_text_bytes: 7,
        ..Limits::default()
    };
    // The smallest element budget that draws the content in user space.
    let fits = (1..200)
        .find(|&elements| convert_with(&markup("userSpaceOnUse", 1), &limits(elements)).is_ok())
        .expect("a budget that fits");
    convert_with(&markup("objectBoundingBox", 1), &limits(fits))
        .expect("measuring has budgets of its own");
    // Those budgets still bound the work of measuring nested groups again.
    let error = convert_with(&markup("objectBoundingBox", 2), &limits(fits + 10))
        .expect_err("text measured twice");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert!(
        error.message().contains("bytes of text"),
        "{}",
        error.message()
    );
    // An OpenType SVG glyph still charges measuring to the font's budget.
    let used = |units: &str| {
        let markup = svg(&format!(
            r##"<defs><clipPath id="box" clipPathUnits="{units}"><rect width="1" height="1"/></clipPath></defs>
            <g id="glyph2"><g clip-path="url(#box)">{}</g></g>"##,
            r#"<rect width="10" height="10"/>"#.repeat(6),
        ));
        let mut budget = GlyphBudget {
            elements: 100,
            pixels: 0,
        };
        convert_glyph(
            markup.as_bytes(),
            glyph_request(),
            &Limits::default(),
            &CancelToken::new(),
            &mut budget,
        )
        .expect("glyph");
        100 - budget.elements
    };
    assert!(used("objectBoundingBox") >= used("userSpaceOnUse") + 6);
}

#[test]
fn fixed_path_budget_also_charges_reused_geometry() {
    let path = " L1 1".repeat(1024);
    let copies = r##"<use href="#path"/>"##.repeat(super::MAX_PATH_SEGMENTS / 1024 + 1);
    let markup = svg(&format!(
        r#"<defs><path id="path" d="M0 0{path}"/></defs>{copies}"#
    ));
    let error = convert_with(&markup, &Limits::unlimited()).expect_err("fixed path budget");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert!(error.message().contains("path segments"));
}

#[test]
fn stylesheet_budget_charges_cascaded_declarations() {
    let declarations = "fill: red;".repeat(1024);
    let shapes = r#"<rect width="1" height="1"/>"#.repeat(2048);
    let markup = svg(&format!("<style>rect {{{declarations}}}</style>{shapes}"));
    let error = convert_with(&markup, &Limits::unlimited()).expect_err("cascade work budget");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert!(error.message().contains("CSS selectors or declarations"));
}

#[test]
fn xml_reservations_are_bounded_and_dtds_are_disabled() {
    let limits = Limits {
        max_svg_elements: 4,
        ..Limits::default()
    };
    convert_with(&svg("<!-- <!DOCTYPE svg> --> <text>A = B</text>"), &limits)
        .expect("ordinary comment and text");
    let reserve = svg(&format!("<!-- {} -->", "=".repeat(256)));
    assert_eq!(
        convert_with(&reserve, &limits)
            .expect_err("reservation")
            .code(),
        ErrorCode::LimitExceeded
    );
    let dtd = format!("<!DOCTYPE svg>{}", svg(""));
    assert_eq!(
        convert_with(&dtd, &limits).expect_err("DTD").code(),
        ErrorCode::UnsupportedImage
    );
}

#[test]
fn switch_draws_the_first_child_whose_conditions_pass() {
    // Illustrator keeps its editing data in a `foreignObject` that requires
    // an extension; viewers draw the group after it, and nothing is lost.
    let illustrator = draw(
        r#"<switch><foreignObject requiredExtensions="http://ns.adobe.com/AdobeIllustrator/10.0/" width="1" height="1"/><g><rect width="10" height="10"/></g></switch>"#,
    );
    assert_eq!(paths(&illustrator).len(), 1);
    assert!(
        illustrator.warnings.is_empty(),
        "{:?}",
        illustrator.warnings
    );
    // No extension is supported, and an empty `systemLanguage` never
    // matches: the circle after both rectangles draws.
    let conditions = draw(
        r#"<switch><rect requiredExtensions="urn:example" width="1" height="1"/><rect systemLanguage="" width="2" height="2"/><circle r="3"/></switch>"#,
    );
    let drawn = paths(&conditions);
    assert_eq!(drawn.len(), 1);
    let Rect { width, .. } = bounds(&drawn[0].path).unwrap();
    assert!((width - 6.0).abs() < 0.01, "drew a {width} wide shape");
    // Children that draw nothing are skipped, and only one child draws.
    let skipped = draw(
        r#"<switch><defs/><title>Logo</title><rect width="4" height="4"/><circle r="5"/></switch>"#,
    );
    assert_eq!(paths(&skipped).len(), 1);
    // A `foreignObject` without conditions would draw in a browser, so its
    // fallback still comes with the warning.
    let html = draw(
        r#"<switch><foreignObject width="1" height="1"/><rect width="4" height="4"/></switch>"#,
    );
    assert_eq!(paths(&html).len(), 1);
    assert_eq!(html.warnings.len(), 1, "{:?}", html.warnings);
}
