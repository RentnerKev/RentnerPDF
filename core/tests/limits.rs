//! Resource limits that are not tied to one decoder (D-14, 07 – Security):
//! text per paragraph, font files, `Limits::unlimited` and limits per
//! document. The decoders' limits are tested with them (`decode.rs`,
//! `images.rs`, `svg.rs`, `markup/limits.rs`).

mod common;

use std::sync::{Arc, mpsc};

use common::{assert_error, engine_options, noto_sans};
use rentnerpdf::{Engine, EngineOptions, ErrorCode, Limits};

fn limited(limits: Limits) -> Engine {
    Engine::new(EngineOptions {
        limits,
        ..engine_options()
    })
    .expect("engine")
}

fn text_document(text: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"children":[{{"t":"view","children":[{{"t":"text","text":"{text}"}}]}}]}}]}}"#
    )
}

#[test]
fn a_text_beyond_max_text_bytes_fails_with_its_path() {
    let engine = limited(Limits {
        max_text_bytes: 16,
        ..Limits::default()
    });
    // UTF-8 bytes count: 16 bytes in 8 characters.
    assert!(engine.render(&text_document("ääääääää")).is_ok());
    let error = engine
        .render(&text_document("äääääääää"))
        .expect_err("17 bytes");
    assert_error(
        &error,
        ErrorCode::LimitExceeded,
        "pages[0].children[0].children[0]",
    );
    assert_eq!(error.message(), "the text has 18 bytes, the limit is 16");
}

#[test]
fn preserved_tabs_count_against_max_text_bytes_once_expanded() {
    // A preserved tab becomes up to eight spaces; shaping sees those.
    let engine = limited(Limits {
        max_text_bytes: 16,
        ..Limits::default()
    });
    let render = |text: &str| {
        engine.render(&format!(
            r#"{{"v":1,"pages":[{{"children":[{{"t":"text","className":"whitespace-pre","text":{text}}}]}}]}}"#
        ))
    };
    assert!(render(r#""\t\t""#).is_ok());
    for (text, bytes) in [
        (r#""\t\ta""#, 17),
        (r#"["a",{"t":"span","text":"\t\t\t"}]"#, 24),
    ] {
        let error = render(text).expect_err("over the limit once expanded");
        assert_error(&error, ErrorCode::LimitExceeded, "pages[0].children[0]");
        assert_eq!(
            error.message(),
            format!("the text has {bytes} bytes once its tabs are expanded, the limit is 16")
        );
    }
}

#[test]
fn table_cell_values_count_against_max_text_bytes() {
    let engine = limited(Limits {
        max_text_bytes: 4,
        ..Limits::default()
    });
    let table = |value: i64| {
        format!(
            r#"{{"v":1,"pages":[{{"children":[{{"t":"table","children":[{{"t":"row","children":[{{"t":"cell","value":{value}}}]}}]}}]}}]}}"#
        )
    };
    assert!(engine.render(&table(1234)).is_ok());
    let error = engine.render(&table(123_456)).expect_err("too long");
    assert_error(
        &error,
        ErrorCode::LimitExceeded,
        "pages[0].children[0].children[0].children[0]",
    );
}

#[test]
fn a_font_beyond_max_font_bytes_is_refused() {
    let font = noto_sans("NotoSans-Regular.ttf");
    let limits = Limits {
        max_font_bytes: font.len() - 1,
        ..Limits::default()
    };
    let error = Engine::new(EngineOptions {
        fonts: vec![font.clone()],
        limits,
        ..EngineOptions::default()
    })
    .err()
    .expect("font too large");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert!(error.message().starts_with("font 0 has"), "{error}");

    let engine = Engine::new(EngineOptions {
        limits,
        ..EngineOptions::default()
    })
    .expect("engine without fonts");
    let error = engine
        .register_default_font(font.clone())
        .expect_err("font too large");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert_eq!(engine.faces().len(), 0);

    let exact = Engine::new(EngineOptions {
        limits: Limits {
            max_font_bytes: font.len(),
            ..Limits::default()
        },
        ..EngineOptions::default()
    })
    .expect("engine");
    exact.register_font(font).expect("the limit is inclusive");
}

#[test]
fn unlimited_lifts_every_configurable_limit() {
    let unlimited = Limits::unlimited();
    for (name, value) in [
        ("max_input_bytes", unlimited.max_input_bytes),
        ("max_pages", unlimited.max_pages),
        ("max_nodes", unlimited.max_nodes),
        ("max_depth", unlimited.max_depth),
        ("max_class_name_bytes", unlimited.max_class_name_bytes),
        ("max_classes", unlimited.max_classes),
        ("max_asset_bytes", unlimited.max_asset_bytes),
        ("max_svg_elements", unlimited.max_svg_elements),
        ("max_text_bytes", unlimited.max_text_bytes),
        ("max_font_bytes", unlimited.max_font_bytes),
    ] {
        assert_eq!(value, usize::MAX, "{name}");
    }
    assert_eq!(unlimited.max_image_pixels, u64::MAX);
    assert_eq!(unlimited.max_total_image_pixels, u64::MAX);
    assert_eq!(unlimited.max_letterhead_parse_bytes, u64::MAX);

    // 600 classes break the default limit of 512 per `className`.
    let classes = vec!["p-1"; 600].join(" ");
    let json = format!(
        r#"{{"v":1,"pages":[{{"children":[{{"t":"text","className":"{classes}","text":"x"}}]}}]}}"#
    );
    let error = limited(Limits::default())
        .render(&json)
        .expect_err("too many classes");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    assert!(limited(unlimited).render(&json).is_ok());
}

#[test]
fn the_parsers_keep_their_fixed_depth_with_unlimited_limits() {
    // The IR reader accepts up to 127 JSON containers: two per node level, five
    // around the nodes. Nodes are decoded in place, so a document beyond
    // that depth takes as much stack as the deepest one the parser reads;
    // both fit the render threads hosts render on.
    let nested = |depth: usize| {
        let mut json = String::from(r#"{"t":"text","text":"x"}"#);
        for _ in 0..depth {
            json = format!(r#"{{"t":"view","children":[{json}]}}"#);
        }
        format!(r#"{{"v":1,"pages":[{{"children":[{json}]}}]}}"#)
    };
    let engine = Arc::new(limited(Limits::unlimited()));
    let (sender, receiver) = mpsc::channel();
    engine.spawn(move |engine| {
        let deepest = engine.render(&nested(61)).map(drop);
        let deeper = engine.render(&nested(62)).map(drop);
        sender.send((deepest, deeper)).expect("the test waits");
    });
    let (deepest, deeper) = receiver.recv().expect("render thread");
    deepest.expect("the deepest document the parser reads");
    let error = deeper.expect_err("too deep for the parser");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert!(error.message().starts_with("recursion limit exceeded"));
}

#[test]
fn limits_apply_to_each_document_on_its_own() {
    // Four nodes per document; the engine's renders never add up.
    let engine = limited(Limits {
        max_nodes: 4,
        max_pages: 1,
        ..Limits::default()
    });
    let json = r#"{"v":1,"pages":[{"children":[{"t":"view","children":[{"t":"text","text":"a"},{"t":"text","text":"b"}]},{"t":"text","text":"c"}]}]}"#;
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| (0..5).all(|_| engine.render(json).is_ok())))
            .collect();
        for handle in handles {
            assert!(handle.join().expect("render thread"));
        }
    });
}

#[test]
fn inline_styles_markers_and_number_formats_use_byte_limits() {
    let engine = limited(Limits {
        max_text_bytes: 4,
        max_class_name_bytes: 4,
        ..Limits::default()
    });
    let render =
        |child: &str| engine.render(&format!(r#"{{"v":1,"pages":[{{"children":[{child}]}}]}}"#));
    let good = r#"{"t":"text","style":{"width":"12pt"},"markers":[{"name":"head","value":"abcd"}],"text":"one"}"#;
    assert!(render(good).is_ok());
    for (child, path) in [
        (good.replace("12pt", "123pt"), "style"),
        (good.replace("head", "title"), "markers[0].name"),
        (good.replace("abcd", "abcde"), "markers[0].value"),
        (
            r#"{"t":"table","columns":[{"format":{"prefix":"abcde"}}]}"#.to_owned(),
            "columns[0].format.prefix",
        ),
    ] {
        let error = render(&child).expect_err("over configured byte limit");
        assert_eq!(error.code(), ErrorCode::LimitExceeded);
        assert!(
            error.path().is_some_and(|actual| actual.ends_with(path)),
            "{error}"
        );
    }
}

#[test]
fn text_parts_and_marker_assignments_count_toward_max_nodes() {
    let engine = limited(Limits {
        max_nodes: 3,
        ..Limits::default()
    });
    let render = |parts: &str| {
        engine.render(&format!(r#"{{"v":1,"pages":[{{"children":[{{"t":"text","markers":[{{"name":"x"}}],"text":[{parts}]}}]}}]}}"#))
    };
    assert!(render(r#""a""#).is_ok());
    assert_eq!(
        render(r#""a","b""#).expect_err("four nodes").code(),
        ErrorCode::LimitExceeded
    );
}

#[test]
fn nested_inline_spans_share_the_paragraph_limits() {
    let json = r#"{"v":1,"pages":[{"children":[{"t":"text","text":["a",
        {"t":"span","text":["β",{"t":"span","text":"cd"}]}]}]}]}"#;
    let cases = [
        (
            Limits {
                max_depth: 2,
                ..Limits::default()
            },
            "text[1].text[1]",
        ),
        (
            Limits {
                max_nodes: 4,
                ..Limits::default()
            },
            "text[1]",
        ),
        (
            Limits {
                max_text_bytes: 4,
                ..Limits::default()
            },
            "text[1].text[1]",
        ),
    ];
    for (limits, suffix) in cases {
        let error = limited(limits)
            .render(json)
            .expect_err("over configured limit");
        assert_eq!(error.code(), ErrorCode::LimitExceeded);
        assert!(
            error.path().is_some_and(|path| path.ends_with(suffix)),
            "{error}"
        );
    }
}

#[test]
fn repeated_marker_fields_are_checked_on_estimate_and_resolution() {
    let engine = limited(Limits {
        max_text_bytes: 5,
        ..Limits::default()
    });
    let render = |first: &str, second: &str| {
        engine.render(&format!(r#"{{"v":1,"pages":[{{"children":[
        {{"t":"text","text":"A","markers":[{{"name":"x","value":"{first}"}}]}},
        {{"t":"text","text":"A"}},
        {{"t":"text","text":"B","markers":[{{"name":"x","value":"{second}"}}]}},
        {{"t":"text","text":[{{"t":"marker","name":"x","select":"last"}},{{"t":"marker","name":"x","select":"last"}}]}}
    ]}}]}}"#))
    };
    assert!(render("a", "ab").is_ok());
    for (first, second) in [("abc", "ab"), ("a", "abc")] {
        let error = render(first, second).expect_err("expanded text is six bytes");
        assert_error(&error, ErrorCode::LimitExceeded, "pages[0].children[3]");
    }
}

#[test]
fn binding_size_checks_accept_the_boundary_before_copying() {
    let limits = Limits {
        max_input_bytes: 3,
        max_asset_bytes: 4,
        max_font_bytes: 2,
        ..Limits::default()
    };
    assert!(limits.check_input_sizes(3, [1, 3].into_iter()).is_ok());
    assert!(limits.check_font_size(2, 0).is_ok());
    for result in [
        limits.check_input_sizes(4, [].into_iter()),
        limits.check_input_sizes(0, [2, 3].into_iter()),
        limits.check_font_size(3, 0),
    ] {
        assert_eq!(
            result.expect_err("over configured byte limit").code(),
            ErrorCode::LimitExceeded
        );
    }
}
