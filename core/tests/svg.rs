//! SVG nodes: vector output, text in the engine's fonts, limits and errors.
//! Sizing and `preserveAspectRatio` are covered by the layout scenarios.
mod common;

#[path = "svg/hostile.rs"]
mod hostile;

use common::{assert_error, contains, count, engine, engine_options, fixture, render, streams};
use rentnerpdf::{Engine, EngineOptions, ErrorCode, Limits, RenderInput};

fn chart() -> Vec<u8> {
    fixture("images/chart.svg")
}

/// A 300 × 300 pt page with the given children (JSON).
fn document(children: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":300,"height":300}},"children":[{children}]}}]}}"#
    )
}

fn render_svg(markup: &str) -> Result<Vec<u8>, rentnerpdf::Error> {
    render(
        &document(r#"{"t":"text","text":"x"},{"t":"svg","asset":0}"#),
        vec![markup.as_bytes().to_vec()],
    )
}

#[test]
fn svgs_are_drawn_as_vectors() {
    let pdf = render(
        &document(r#"{"t":"svg","asset":0,"alt":"Chart"}"#),
        vec![chart()],
    )
    .expect("render");
    assert!(!contains(&pdf, "/Subtype/Image"), "no raster fallback");
    let content = streams(&pdf).join("\n");
    // The first bar is a path in SVG user units, filled with the gradient
    // (a shading pattern).
    assert!(
        content.contains("30 60 m 60 60 l 60 100 l 30 100 l") && content.contains("/Pattern cs"),
        "the bars are paths"
    );
    assert!(
        contains(&pdf, "/ShadingType"),
        "the gradient is a PDF shading"
    );
}

#[test]
fn svg_text_uses_the_engines_fonts_as_real_text() {
    let pdf = render(
        &document(r#"{"t":"text","text":"Revenue"},{"t":"svg","asset":0}"#),
        vec![chart()],
    )
    .expect("render");
    // The SVG's `sans-serif` resolves to the engine's font, which the text
    // node uses too: one embedded font program, with the label's glyphs.
    assert_eq!(count(&pdf, "/Type/FontDescriptor"), 1);
    let tounicode = streams(&pdf)
        .into_iter()
        .filter(|stream| stream.contains("beginbfchar") || stream.contains("beginbfrange"))
        .collect::<String>();
    assert!(!tounicode.is_empty(), "text is extractable");
}

#[test]
fn equal_svgs_render_the_same_bytes_with_and_without_the_cache() {
    let json = document(r#"{"t":"svg","asset":0},{"t":"svg","asset":1}"#);
    let input = || RenderInput::new(json.as_bytes()).with_assets(vec![chart(), chart()]);
    let uncached = Engine::new(EngineOptions {
        cache: rentnerpdf::CacheOptions {
            max_image_bytes: 0,
            ..rentnerpdf::CacheOptions::default()
        },
        ..engine_options()
    })
    .expect("engine")
    .render(input())
    .expect("uncached");
    let engine = engine();
    assert!(engine.render(input()).expect("first") == uncached);
    assert!(engine.render(input()).expect("cached") == uncached);
}

#[test]
fn registering_a_font_updates_svg_text() {
    let json = document(r#"{"t":"svg","asset":0}"#);
    let input = || RenderInput::new(json.as_bytes()).with_assets(vec![chart()]);
    let engine = Engine::new(EngineOptions {
        fonts: vec![common::noto_sans("NotoSans-Bold.ttf")],
        ..EngineOptions::default()
    })
    .expect("engine");
    let bold = engine.render(input()).expect("bold");
    let old_fonts = engine.fonts();
    engine
        .register_font(common::noto_sans("NotoSans-Regular.ttf"))
        .expect("font");
    // The cached SVG was laid out with the old font set; it is parsed again
    // and its normal-weight text now finds the regular face.
    let both = engine.render(input()).expect("both");
    assert!(contains(&bold, "NotoSans-Bold") && !contains(&bold, "NotoSans-Regular"));
    assert!(contains(&both, "NotoSans-Regular") && !contains(&both, "NotoSans-Bold"));
    // A render pinned to the old set never gets the SVG cached for the new
    // one, and does not replace it either.
    let pinned = engine
        .render(input().with_fonts(old_fonts))
        .expect("pinned");
    assert!(pinned == bold);
    assert!(engine.render(input()).expect("again") == both);
}

#[test]
fn invalid_svgs_are_unsupported_images_with_the_node_path() {
    let cases = [
        ("<svg", "not valid XML"),
        (
            "<html xmlns=\"http://www.w3.org/1999/xhtml\"/>",
            "root element is <html>",
        ),
        // No namespace: not an SVG either.
        ("<svg width=\"10\" height=\"10\"/>", "root element is <svg>"),
        (
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"0\" height=\"10\"/>",
            "no valid size",
        ),
    ];
    for (markup, message) in cases {
        let error = render_svg(markup).expect_err(markup);
        assert_eq!(
            error.code(),
            ErrorCode::UnsupportedImage,
            "{markup}: {error}"
        );
        assert_eq!(error.path(), Some("pages[0].children[1]"), "{markup}");
        assert!(error.message().contains(message), "{markup}: {error}");
    }
    let error = render(
        &document(r#"{"t":"svg","asset":0}"#),
        vec![vec![0x1F, 0x8B, 8, 0]],
    )
    .expect_err("svgz");
    assert!(error.message().contains("gzip"), "{error}");
    let error = render(
        &document(r#"{"t":"svg","asset":0}"#),
        vec![vec![0xFF, 0xFE]],
    )
    .expect_err("not UTF-8");
    assert!(error.message().contains("UTF-8"), "{error}");
}

#[test]
fn use_references_are_counted_as_they_expand() {
    // Ten levels of ten references: 10^10 elements once expanded.
    let mut markup = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><defs><rect id="l0" width="1" height="1"/>"#,
    );
    for level in 1..=10 {
        markup.push_str(&format!(r#"<g id="l{level}">"#));
        for _ in 0..10 {
            markup.push_str(&format!(r##"<use href="#l{}"/>"##, level - 1));
        }
        markup.push_str("</g>");
    }
    markup.push_str(r##"</defs><use href="#l10"/></svg>"##);
    let error = render_svg(&markup).expect_err("reference bomb");
    assert_error(&error, ErrorCode::LimitExceeded, "pages[0].children[1]");

    // A smaller limit applies to ordinary documents too.
    let limited = Engine::new(EngineOptions {
        limits: Limits {
            max_svg_elements: 10,
            ..Limits::default()
        },
        ..engine_options()
    })
    .expect("engine");
    let json = document(r#"{"t":"svg","asset":0}"#);
    let error = limited
        .render(RenderInput::new(json.as_bytes()).with_assets(vec![chart()]))
        .expect_err("chart has more than 10 elements");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
}

#[test]
fn nothing_outside_the_markup_is_loaded() {
    // A file next to the test binary must not be read.
    let path = std::env::current_dir()
        .expect("cwd")
        .join("Cargo.toml")
        .display()
        .to_string()
        .replace('\\', "/");
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><image href="{path}" width="10" height="10"/><image href="https://example.com/a.png" width="10" height="10"/></svg>"#
    );
    let pdf = render_svg(&markup).expect("render");
    assert!(!contains(&pdf, "/Subtype/Image"));
}

#[test]
fn hyperlinks_in_svgs_pass_strict_mode() {
    // A link is navigated to, not loaded: it is no external reference.
    let strict = Engine::new(EngineOptions {
        strict: true,
        ..engine_options()
    })
    .expect("engine");
    let markup = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><a href="https://example.com"><rect width="10" height="10"/></a></svg>"#;
    let json = document(r#"{"t":"svg","asset":0,"alt":"Logo"}"#);
    let pdf = strict
        .render(RenderInput::new(json.as_bytes()).with_assets(vec![markup.as_bytes().to_vec()]))
        .expect("the link's content draws");
    assert!(
        streams(&pdf)
            .join("\n")
            .contains("0 0 m 10 0 l 10 10 l 0 10 l")
    );
}

#[test]
fn raster_images_inside_svgs_count_against_the_pixel_limit() {
    let png = fixture("images/rgb.png");
    let base64 = base64_encode(&png);
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><image href="data:image/png;base64,{base64}" width="40" height="20"/></svg>"#
    );
    let pdf = render_svg(&markup).expect("embedded image");
    assert!(contains(&pdf, "/Subtype/Image"));

    let url_safe = base64
        .trim_end_matches('=')
        .replace('+', "%2D")
        .replace('/', "%5F");
    let url_markup = markup.replace(&base64, &format!("%20{url_safe}%0A"));
    assert_eq!(
        render_svg(&url_markup).expect("URL-safe embedded image"),
        pdf
    );

    let encoded: String = png.iter().map(|byte| format!("%{byte:02X}")).collect();
    let percent_markup = markup.replace(&format!(";base64,{base64}"), &format!(",{encoded}"));
    assert_eq!(
        render_svg(&percent_markup).expect("percent-encoded image"),
        pdf
    );

    let limited = Engine::new(EngineOptions {
        limits: Limits {
            max_image_pixels: 40 * 20 - 1,
            ..Limits::default()
        },
        ..engine_options()
    })
    .expect("engine");
    let json = document(r#"{"t":"svg","asset":0}"#);
    let error = limited
        .render(RenderInput::new(json.as_bytes()).with_assets(vec![markup.into_bytes()]))
        .expect_err("pixels");
    assert_error(&error, ErrorCode::LimitExceeded, "pages[0].children[0]");
}

#[test]
fn embedded_raster_budget_is_checked_before_decoding() {
    use rentnerpdf::WarningCode;

    let png = fixture("images/rgb.png");
    // Keep the PNG header and omit the image data.
    let base64 = base64_encode(&png[..33]);
    let markup = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg"><image href="data:image/png;base64,{base64}"/></svg>"#
    );
    let json = document(r#"{"t":"svg","asset":0}"#);
    for (max_total_image_pixels, code, warning) in [
        (799, ErrorCode::LimitExceeded, None),
        (
            800,
            ErrorCode::UnsupportedImage,
            Some(WarningCode::UnsupportedSvgFeature),
        ),
    ] {
        let engine = Engine::new(EngineOptions {
            strict: true,
            limits: Limits {
                max_total_image_pixels,
                ..Limits::default()
            },
            ..EngineOptions::default()
        })
        .expect("engine");
        let error = engine
            .render(RenderInput::new(json.as_bytes()).with_assets(vec![markup.as_bytes().to_vec()]))
            .expect_err("the embedded image is refused");
        assert_eq!(error.code(), code);
        assert_eq!(error.warning(), warning);
        assert_eq!(error.path(), Some("pages[0].children[0]"));
    }
}

#[test]
fn a_cached_svg_uses_the_same_render_budget_as_a_cold_svg() {
    let png = fixture("images/rgb.png");
    let base64 = base64_encode(&png);
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><defs><image id="raster" href="data:image/png;base64,{base64}" width="40" height="20"/></defs><use href="#raster"/><use href="#raster"/></svg>"##
    );
    let svg = markup.into_bytes();
    let repeated_svg = document(r#"{"t":"svg","asset":0},{"t":"svg","asset":0}"#);
    let combined = document(r#"{"t":"image","asset":0},{"t":"svg","asset":1}"#);
    for warm_cache in [false, true] {
        let engine = Engine::new(EngineOptions {
            limits: Limits {
                max_total_image_pixels: 40 * 20,
                ..Limits::default()
            },
            ..EngineOptions::default()
        })
        .expect("engine");
        let draw_svg = || {
            engine.render(RenderInput::new(repeated_svg.as_bytes()).with_assets(vec![svg.clone()]))
        };
        if warm_cache {
            draw_svg().expect("both uses share one raster decode");
            assert!(engine.stats().image_cache_bytes > 0);
        }
        let error = engine
            .render(
                RenderInput::new(combined.as_bytes()).with_assets(vec![png.clone(), svg.clone()]),
            )
            .expect_err("the PNG and the image inside the SVG share the budget");
        assert_error(&error, ErrorCode::LimitExceeded, "pages[0].children[1]");
        draw_svg().expect("a new render starts with the full pixel budget");
    }
}

#[test]
fn a_buffer_is_either_an_image_or_an_svg() {
    let error = render(
        &document(r#"{"t":"svg","asset":0},{"t":"image","asset":0}"#),
        vec![chart()],
    )
    .expect_err("two kinds");
    assert_error(
        &error,
        ErrorCode::InvalidDocument,
        "pages[0].children[1].asset",
    );
    let error =
        render(&document(r#"{"t":"svg","asset":2}"#), vec![chart()]).expect_err("missing asset");
    assert_eq!(error.path(), Some("pages[0].children[0].asset"));
}

#[test]
fn rendering_svgs_is_deterministic() {
    let json = document(r#"{"t":"svg","asset":0,"className":"w-full"}"#);
    let render = || {
        engine()
            .render(RenderInput::new(json.as_bytes()).with_assets(vec![chart()]))
            .expect("render")
    };
    assert!(render() == render());
}

fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let value = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |value, (index, byte)| {
                value | u32::from(*byte) << (16 - 8 * index)
            });
        for index in 0..4 {
            if index <= chunk.len() {
                out.push(char::from(
                    ALPHABET[(value >> (18 - 6 * index) & 63) as usize],
                ));
            } else {
                out.push('=');
            }
        }
    }
    out
}
