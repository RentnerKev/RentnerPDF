//! Images: decoding and embedding, sizing as replaced boxes, `object-fit`,
//! page placement, limits and errors.
mod common;

use std::num::NonZeroUsize;

use common::{contains, engine, fixture, page_count, streams};
use rentnerpdf::{
    CacheOptions, Engine, EngineOptions, ErrorCode, Limits, RenderInput, Threads, WarningCode,
};

/// `rgb.png`: 40 × 20 pixels, so 30 × 15 pt.
fn rgb() -> Vec<u8> {
    fixture("images/rgb.png")
}

/// A page of `width` × `height` pt with the given children (JSON).
fn document(width: u32, height: u32, children: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":{width},"height":{height}}},"children":[{children}]}}]}}"#
    )
}

fn render(json: &str, assets: Vec<Vec<u8>>) -> Result<Vec<u8>, rentnerpdf::Error> {
    engine().render(RenderInput::new(json.as_bytes()).with_assets(assets))
}

/// An image drawn on a page: its size and its top-left corner in points
/// from the page's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Draw {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

/// Every image draw (`a 0 0 d e f cm /xN Do`) of a one-page PDF of the
/// given page height, in drawing order.
fn draws(pdf: &[u8], page_height: f32) -> Vec<Draw> {
    let mut found = Vec::new();
    for stream in streams(pdf) {
        let tokens: Vec<&str> = stream.split_whitespace().collect();
        for (index, token) in tokens.iter().enumerate() {
            if !(token.starts_with("cm/x") && tokens.get(index + 1) == Some(&"Do")) {
                continue;
            }
            let numbers: Vec<f32> = tokens[index.saturating_sub(6)..index]
                .iter()
                .map(|value| value.parse().expect("matrix number"))
                .collect();
            let [width, _, _, height, x, bottom] = numbers[..] else {
                panic!("unexpected matrix {numbers:?}");
            };
            found.push(Draw {
                x,
                y: page_height - bottom - height,
                width,
                height,
            });
        }
    }
    found
}

fn assert_draw(actual: Draw, expected: Draw) {
    let close = |a: f32, b: f32| (a - b).abs() < 0.01;
    assert!(
        close(actual.x, expected.x)
            && close(actual.y, expected.y)
            && close(actual.width, expected.width)
            && close(actual.height, expected.height),
        "expected {expected:?}, got {actual:?}"
    );
}

const fn draw(x: f32, y: f32, width: f32, height: f32) -> Draw {
    Draw {
        x,
        y,
        width,
        height,
    }
}

/// Image XObjects in the PDF (a soft mask is one too).
fn image_objects(pdf: &[u8]) -> usize {
    String::from_utf8_lossy(pdf)
        .matches("/Subtype/Image")
        .count()
}

#[test]
fn every_supported_format_is_embedded() {
    let cases = [
        // Opaque PNGs pass through: their compressed rows with the PNG predictor.
        ("images/rgb.png", "/Predictor 15", 1),
        // Alpha becomes a soft mask: two image objects.
        ("images/rgba.png", "/SMask", 2),
        // JPEGs pass through as DCT streams.
        ("images/photo.jpg", "/DCTDecode", 1),
        // GIFs and WebPs are decoded; opaque ones need no soft mask.
        ("images/frames.gif", "/Width 16/Height 16", 1),
        ("images/lossless.webp", "/Width 24/Height 12", 1),
    ];
    for (path, marker, objects) in cases {
        let pdf = render(
            &document(200, 200, r#"{"t":"image","asset":0,"alt":"Pattern"}"#),
            vec![fixture(path)],
        )
        .unwrap_or_else(|error| panic!("{path}: {error}"));
        assert!(contains(&pdf, marker), "{path} has {marker}");
        assert_eq!(image_objects(&pdf), objects, "{path}");
        assert_eq!(draws(&pdf, 200.0).len(), 1, "{path}");
    }
}

#[test]
fn an_image_drawn_twice_is_embedded_once() {
    let children = r#"{"t":"image","asset":0},{"t":"image","asset":0},{"t":"image","asset":1}"#;
    // The second buffer holds the same bytes: equal content is one object.
    let pdf = render(&document(200, 200, children), vec![rgb(), rgb()]).expect("render");
    assert_eq!(draws(&pdf, 200.0).len(), 3);
    assert_eq!(image_objects(&pdf), 1);
}

#[test]
fn the_natural_size_is_one_css_pixel_per_image_pixel() {
    let pdf = render(
        &document(200, 200, r#"{"t":"image","asset":0}"#),
        vec![rgb()],
    )
    .expect("render");
    assert_draw(draws(&pdf, 200.0)[0], draw(0.0, 0.0, 30.0, 15.0));
}

#[test]
fn one_given_dimension_keeps_the_aspect_ratio() {
    let children = r#"
        {"t":"image","asset":0,"className":"w-[60pt]"},
        {"t":"image","asset":0,"style":{"height":30}},
        {"t":"image","asset":0,"className":"w-[60pt] h-[10pt]"}"#;
    let pdf = render(&document(200, 200, children), vec![rgb()]).expect("render");
    let draws = draws(&pdf, 200.0);
    assert_draw(draws[0], draw(0.0, 0.0, 60.0, 30.0));
    assert_draw(draws[1], draw(0.0, 30.0, 60.0, 30.0));
    // Both given: the image fills the box (`object-fill`).
    assert_draw(draws[2], draw(0.0, 60.0, 60.0, 10.0));
}

#[test]
fn images_shrink_to_their_container_like_tailwind_preflight() {
    let children = r#"
        {"t":"view","className":"w-[20pt]","children":[{"t":"image","asset":0}]},
        {"t":"view","className":"w-[20pt]","children":[{"t":"image","asset":0,"className":"max-w-none"}]}"#;
    let pdf = render(&document(200, 200, children), vec![rgb()]).expect("render");
    let draws = draws(&pdf, 200.0);
    // `max-width: 100%` scales the image down, keeping its ratio.
    assert_draw(draws[0], draw(0.0, 0.0, 20.0, 10.0));
    // Without it, the image overflows its container, as in a browser.
    assert_draw(draws[1], draw(0.0, 10.0, 30.0, 15.0));
}

#[test]
fn min_and_max_sizes_keep_the_aspect_ratio() {
    let children = r#"
        {"t":"image","asset":0,"className":"max-h-[5pt]"},
        {"t":"image","asset":0,"className":"min-w-[90pt]"}"#;
    let pdf = render(&document(200, 200, children), vec![rgb()]).expect("render");
    let draws = draws(&pdf, 200.0);
    assert_draw(draws[0], draw(0.0, 0.0, 10.0, 5.0));
    assert_draw(draws[1], draw(0.0, 5.0, 90.0, 45.0));
}

#[test]
fn padding_and_borders_surround_the_content_box() {
    let children = r#"{"t":"image","asset":0,"className":"w-[40pt] p-[5pt]"}"#;
    let pdf = render(&document(200, 200, children), vec![rgb()]).expect("render");
    // Border-box sizing: 30 pt of content in a 40 pt box, ratio on the content.
    assert_draw(draws(&pdf, 200.0)[0], draw(5.0, 5.0, 30.0, 15.0));
}

#[test]
fn object_fit_and_position_place_the_image_in_its_box() {
    let children = r#"
        {"t":"image","asset":0,"className":"w-[60pt] h-[60pt] object-contain"},
        {"t":"image","asset":0,"className":"w-[60pt] h-[60pt] object-contain object-top"},
        {"t":"image","asset":0,"className":"w-[60pt] h-[60pt] object-cover"},
        {"t":"image","asset":0,"className":"w-[60pt] h-[60pt] object-none object-bottom-right"},
        {"t":"image","asset":0,"className":"w-[60pt] h-[60pt] object-scale-down"}"#;
    let pdf = render(&document(100, 400, children), vec![rgb()]).expect("render");
    let draws = draws(&pdf, 400.0);
    assert_draw(draws[0], draw(0.0, 15.0, 60.0, 30.0));
    assert_draw(draws[1], draw(0.0, 60.0, 60.0, 30.0));
    // Cover: scaled to the larger factor, centered and clipped.
    assert_draw(draws[2], draw(-30.0, 120.0, 120.0, 60.0));
    assert_draw(draws[3], draw(30.0, 225.0, 30.0, 15.0));
    // Scale-down never enlarges: the natural size, centered.
    assert_draw(draws[4], draw(15.0, 262.5, 30.0, 15.0));
    let clips = streams(&pdf)
        .iter()
        .map(|stream| stream.matches("\nW\n").count())
        .sum::<usize>();
    assert_eq!(clips, 1, "only the cover image overflows its box");
}

#[test]
fn typed_object_fit_matches_the_classes() {
    let classes = render(
        &document(
            200,
            200,
            r#"{"t":"image","asset":0,"className":"w-[60pt] h-[60pt] object-cover object-left"}"#,
        ),
        vec![rgb()],
    )
    .expect("render");
    let typed = render(
        &document(
            200,
            200,
            r#"{"t":"image","asset":0,"style":{"width":60,"height":60,"objectFit":"cover","objectPosition":"left"}}"#,
        ),
        vec![rgb()],
    )
    .expect("render");
    assert_eq!(classes, typed);
}

#[test]
fn unsupported_object_values_warn_with_advice() {
    let json = document(
        200,
        200,
        r#"{"t":"image","asset":0,"className":"object-[25%_75%]"}"#,
    );
    let output = engine()
        .render_detailed(RenderInput::new(json.as_bytes()).with_assets(vec![rgb()]))
        .expect("render");
    let warning = &output.warnings[0];
    assert_eq!(warning.code(), WarningCode::UnsupportedClass);
    assert_eq!(warning.path(), Some("pages[0].children[0]"));
    assert!(
        warning.message().contains("object-contain"),
        "{}",
        warning.message()
    );
}

#[test]
fn images_in_a_flex_row_sit_side_by_side() {
    let children = r#"{"t":"view","className":"flex gap-[10pt] items-start","children":[
        {"t":"image","asset":0},{"t":"image","asset":0,"className":"w-[15pt]"}]}"#;
    let pdf = render(&document(200, 200, children), vec![rgb()]).expect("render");
    let draws = draws(&pdf, 200.0);
    assert_draw(draws[0], draw(0.0, 0.0, 30.0, 15.0));
    assert_draw(draws[1], draw(40.0, 0.0, 15.0, 7.5));
}

#[test]
fn images_in_a_narrow_flex_row_shrink_with_their_ratio() {
    // Compressible replaced elements: `max-width: 100%` lets flex items shrink.
    let children = r#"{"t":"view","className":"flex w-[40pt]","children":[
        {"t":"image","asset":0},{"t":"image","asset":0}]}"#;
    let pdf = render(&document(200, 200, children), vec![rgb()]).expect("render");
    let draws = draws(&pdf, 200.0);
    assert_draw(draws[0], draw(0.0, 0.0, 20.0, 10.0));
    assert_draw(draws[1], draw(20.0, 0.0, 20.0, 10.0));
}

#[test]
fn an_image_that_does_not_fit_moves_to_the_next_page_whole() {
    // 80 pt of text lines leave 20 pt; the 30 pt image moves on.
    let lines = ["Line"; 5].join("\\n");
    let children = format!(
        r#"{{"t":"text","text":"{lines}","style":{{"lineHeight":"16pt"}}}},{{"t":"image","asset":0,"className":"w-[60pt]"}}"#
    );
    let pdf = render(&document(200, 100, &children), vec![rgb()]).expect("render");
    assert_eq!(page_count(&pdf), 2);
    let draws = draws(&pdf, 100.0);
    assert_eq!(draws.len(), 1);
    assert_draw(draws[0], draw(0.0, 0.0, 60.0, 30.0));
}

#[test]
fn an_image_taller_than_the_page_is_placed_once() {
    let children = r#"{"t":"image","asset":0,"className":"h-[300pt]"}"#;
    let pdf = render(&document(200, 100, children), vec![rgb()]).expect("render");
    assert_eq!(page_count(&pdf), 1);
    assert_eq!(draws(&pdf, 100.0).len(), 1);
}

#[test]
fn break_rules_apply_to_images() {
    let children =
        r#"{"t":"image","asset":0,"className":"break-after-page"},{"t":"image","asset":0}"#;
    let pdf = render(&document(200, 200, children), vec![rgb()]).expect("render");
    assert_eq!(page_count(&pdf), 2);
}

#[test]
fn unknown_formats_are_unsupported_images_with_the_node_path() {
    let json = document(
        200,
        200,
        r#"{"t":"view","children":[{"t":"text","text":"x"},{"t":"image","asset":0}]}"#,
    );
    for bytes in [b"not an image".to_vec(), Vec::new(), b"<svg/>".to_vec()] {
        let error = render(&json, vec![bytes]).expect_err("unsupported");
        assert_eq!(error.code(), ErrorCode::UnsupportedImage);
        assert_eq!(error.path(), Some("pages[0].children[0].children[1]"));
    }
}

#[test]
fn truncated_headers_are_unsupported_images() {
    for path in ["images/rgb.png", "images/photo.jpg", "images/lossless.webp"] {
        let mut bytes = fixture(path);
        bytes.truncate(12);
        let error = render(
            &document(200, 200, r#"{"t":"image","asset":0}"#),
            vec![bytes],
        )
        .expect_err("truncated");
        assert_eq!(error.code(), ErrorCode::UnsupportedImage, "{path}: {error}");
        assert_eq!(error.path(), Some("pages[0].children[0]"));
    }
}

#[test]
fn corrupt_pixel_data_fails_with_the_node_path_while_writing() {
    let mut bytes = fixture("images/rgba.png");
    // Flip a byte inside the compressed pixel data (IDAT), past the header.
    let idat = bytes
        .windows(4)
        .position(|window| window == b"IDAT")
        .expect("IDAT chunk");
    bytes[idat + 10] ^= 0xFF;
    let json = document(
        200,
        200,
        r#"{"t":"text","text":"x"},{"t":"image","asset":0}"#,
    );
    let error = render(&json, vec![bytes]).expect_err("corrupt");
    assert_eq!(error.code(), ErrorCode::UnsupportedImage, "{error}");
    assert_eq!(error.path(), Some("pages[0].children[1]"));
}

#[test]
fn asset_indices_must_exist() {
    let json = document(200, 200, r#"{"t":"image","asset":1}"#);
    let error = render(&json, vec![rgb()]).expect_err("missing asset");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.path(), Some("pages[0].children[0].asset"));
    // Without any assets, too.
    let error = render(&json, Vec::new()).expect_err("no assets");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    // And bytes inside the JSON are not an image source.
    let error = render(
        &document(200, 200, r#"{"t":"image","src":"logo.png"}"#),
        Vec::new(),
    )
    .expect_err("src");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
}

#[test]
fn unreferenced_assets_are_ignored() {
    let pdf = render(&document(200, 200, ""), vec![b"anything".to_vec()]).expect("render");
    assert_eq!(image_objects(&pdf), 0);
}

#[test]
fn asset_bytes_and_image_pixels_are_limited() {
    let limited = |limits: Limits| {
        Engine::new(EngineOptions {
            limits,
            ..EngineOptions::default()
        })
        .expect("engine")
    };
    let json = document(200, 200, r#"{"t":"image","asset":0}"#);
    let input = || RenderInput::new(json.as_bytes()).with_assets(vec![rgb()]);

    let bytes = limited(Limits {
        max_asset_bytes: rgb().len() - 1,
        ..Limits::default()
    })
    .render(input())
    .expect_err("asset bytes");
    assert_eq!(bytes.code(), ErrorCode::LimitExceeded);

    let pixels = limited(Limits {
        max_image_pixels: 40 * 20 - 1,
        ..Limits::default()
    })
    .render(input())
    .expect_err("pixels");
    assert_eq!(pixels.code(), ErrorCode::LimitExceeded);
    assert_eq!(pixels.path(), Some("pages[0].children[0]"));
    assert!(pixels.message().contains("800 pixels"), "{pixels}");

    limited(Limits {
        max_asset_bytes: rgb().len(),
        max_image_pixels: 40 * 20,
        ..Limits::default()
    })
    .render(input())
    .expect("at the limits");
}

/// A PNG header claiming `width` × `height` RGBA pixels, without pixel data.
fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    // 8 bits per channel, RGBA, deflate, adaptive filter, no interlace; CRC.
    bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes.extend_from_slice(b"\0\0\0\0IEND\xae\x42\x60\x82");
    bytes
}

fn alpha_png(width: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, 64);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().expect("PNG header");
    writer
        .write_image_data(&[13, 148, 136, 128].repeat(width as usize * 64))
        .expect("PNG data");
    writer.finish().expect("PNG end");
    bytes
}

#[test]
fn parallel_pngs_keep_byte_equality_and_cache_access_order() {
    let cache = CacheOptions {
        max_image_bytes: 39_000,
        ..CacheOptions::default()
    };
    let make_engine = |threads| {
        Engine::new(EngineOptions {
            cache,
            threads: Threads::Count(NonZeroUsize::new(threads).expect("positive thread count")),
            ..EngineOptions::default()
        })
        .expect("engine")
    };
    let sequential = make_engine(1);
    let parallel = make_engine(3);
    let first = alpha_png(64);
    let second = alpha_png(68);
    let third = alpha_png(72);
    let three = r#"{"t":"image","asset":0},{"t":"image","asset":1},{"t":"image","asset":2}"#;
    for (children, images) in [
        (three, vec![first.clone(), second.clone(), third.clone()]),
        (three, vec![first.clone(), second.clone(), first.clone()]),
        (three, vec![third.clone(), third, first]),
        (r#"{"t":"image","asset":0}"#, vec![second]),
    ] {
        let json = document(200, 200, children);
        let input = || RenderInput::new(json.as_bytes()).with_assets(images.clone());
        assert_eq!(
            sequential.render(input()).expect("sequential PDF"),
            parallel.render(input()).expect("parallel PDF"),
        );
        assert_eq!(
            sequential.stats().image_cache_bytes,
            parallel.stats().image_cache_bytes,
        );
    }
}

#[test]
fn earlier_png_decode_failure_precedes_later_pixel_limit() {
    let engine = Engine::new(EngineOptions {
        limits: Limits {
            max_total_image_pixels: 2 * 64 * 64,
            ..Limits::default()
        },
        threads: Threads::Count(NonZeroUsize::new(3).expect("positive thread count")),
        ..EngineOptions::default()
    })
    .expect("engine");
    let json = document(
        200,
        200,
        r#"{"t":"image","asset":0},{"t":"image","asset":1},{"t":"image","asset":2}"#,
    );
    let mut broken = alpha_png(64);
    broken[29] ^= 0xFF; // Invalid IHDR CRC, before Krilla reads the pixel data.
    let error = engine
        .render(RenderInput::new(json.as_bytes()).with_assets(vec![
            alpha_png(64),
            broken,
            alpha_png(68),
        ]))
        .expect_err("unreadable PNG");
    assert_eq!(error.code(), ErrorCode::UnsupportedImage);
    assert_eq!(error.path(), Some("pages[0].children[1]"));
    assert!(engine.stats().image_cache_bytes > 0);
}

#[test]
fn the_pixel_limit_applies_before_anything_is_decoded() {
    // 2.5 gigapixels: decoding would need 10 GB.
    let error = render(
        &document(
            200,
            200,
            r#"{"t":"text","text":"x"},{"t":"image","asset":0}"#,
        ),
        vec![png_header(50_000, 50_000)],
    )
    .expect_err("decompression bomb");
    assert_eq!(error.code(), ErrorCode::LimitExceeded, "{error}");
    assert_eq!(error.path(), Some("pages[0].children[1]"));
    assert!(error.message().contains("2500000000 pixels"), "{error}");
}

#[test]
fn total_pixels_count_each_buffer_once_per_render_with_or_without_the_cache() {
    let one = document(
        200,
        200,
        r#"{"t":"image","asset":0},{"t":"image","asset":0}"#,
    );
    let two = document(
        200,
        200,
        r#"{"t":"image","asset":0},{"t":"image","asset":1}"#,
    );
    let limited = |cache_bytes| {
        Engine::new(EngineOptions {
            limits: Limits {
                max_total_image_pixels: 800,
                ..Limits::default()
            },
            cache: rentnerpdf::CacheOptions {
                max_image_bytes: cache_bytes,
                ..rentnerpdf::CacheOptions::default()
            },
            ..EngineOptions::default()
        })
        .expect("engine")
    };
    for engine in [limited(0), limited(1 << 20)] {
        let render_one =
            || engine.render(RenderInput::new(one.as_bytes()).with_assets(vec![rgb()]));
        render_one().expect("two references to an 800-pixel buffer");
        let error = engine
            .render(RenderInput::new(two.as_bytes()).with_assets(vec![rgb(), rgb()]))
            .expect_err("two distinct buffer slots exceed the budget");
        assert_eq!(error.code(), ErrorCode::LimitExceeded);
        assert_eq!(error.path(), Some("pages[0].children[1]"));
        assert!(error.message().contains("maxTotalImagePixels"), "{error}");
        render_one().expect("a new render starts with the full budget");
    }
}

#[test]
fn the_pixel_limits_check_headers_and_frame_dimensions_before_decoding() {
    let json = document(200, 200, r#"{"t":"image","asset":0}"#);
    // Shrink the logical screen to 1 × 1 and preserve the 16 × 16 first frame.
    let mut gif = fixture("images/frames.gif");
    gif[6..10].copy_from_slice(&[1, 0, 1, 0]);
    // An extended WebP declares a 1 × 1 canvas and a 4 × 4 lossy payload.
    // The size is available without the rest of the encoded frame.
    let mut webp = b"RIFF\x28\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
    webp.extend_from_slice(&[0; 10]);
    webp.extend_from_slice(b"VP8 \x0a\0\0\0\x50\x02\0\x9d\x01\x2a\x04\0\x04\0");
    let images = [png_header(4, 4), gif, webp];
    for (limits, message) in [
        (
            Limits {
                max_image_pixels: 8,
                ..Limits::default()
            },
            "the limit is 8",
        ),
        (
            Limits {
                max_total_image_pixels: 8,
                ..Limits::default()
            },
            "maxTotalImagePixels",
        ),
    ] {
        let engine = Engine::new(EngineOptions {
            limits,
            ..EngineOptions::default()
        })
        .expect("engine");
        for image in &images {
            let error = engine
                .render(RenderInput::new(json.as_bytes()).with_assets(vec![image.clone()]))
                .expect_err("the frame exceeds the pixel budget");
            assert_eq!(error.code(), ErrorCode::LimitExceeded);
            assert_eq!(error.path(), Some("pages[0].children[0]"));
            assert!(error.message().contains(message), "{error}");
        }
    }
}

#[test]
fn jpegs_are_embedded_without_re_encoding() {
    let jpeg = fixture("images/photo.jpg");
    let pdf = render(
        &document(200, 200, r#"{"t":"image","asset":0}"#),
        vec![jpeg.clone()],
    )
    .expect("render");
    assert!(
        pdf.windows(jpeg.len()).any(|window| window == jpeg),
        "the JPEG file is a stream of the PDF, byte for byte"
    );
}

#[test]
fn cached_images_render_the_same_bytes() {
    let json = document(
        200,
        200,
        r#"{"t":"image","asset":0},{"t":"image","asset":1},{"t":"image","asset":2},{"t":"image","asset":3}"#,
    );
    let input = || {
        RenderInput::new(json.as_bytes()).with_assets(vec![
            fixture("images/rgba.png"),
            fixture("images/photo.jpg"),
            fixture("images/frames.gif"),
            fixture("images/lossless.webp"),
        ])
    };
    let uncached = Engine::new(EngineOptions {
        fonts: vec![common::noto_sans("NotoSans-Regular.ttf")],
        cache: rentnerpdf::CacheOptions {
            max_image_bytes: 0,
            ..rentnerpdf::CacheOptions::default()
        },
        ..EngineOptions::default()
    })
    .expect("engine")
    .render(input())
    .expect("uncached");
    let engine = engine();
    let first = engine.render(input()).expect("first render");
    // The second render finds every image in the engine's cache.
    let second = engine.render(input()).expect("cached render");
    assert!(first == uncached && second == uncached);
}

#[test]
fn rendering_with_images_is_deterministic() {
    let json = document(
        200,
        200,
        r#"{"t":"image","asset":0},{"t":"image","asset":1},{"t":"image","asset":2}"#,
    );
    let assets = || {
        vec![
            fixture("images/rgba.png"),
            fixture("images/frames.gif"),
            fixture("images/lossless.webp"),
        ]
    };
    let first = render(&json, assets()).expect("render");
    assert_eq!(first, render(&json, assets()).expect("render"));
}
