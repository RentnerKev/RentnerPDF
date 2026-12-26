mod common;

use common::{assert_error, contains, engine, fixture, fixture_input, page_count};
use rentnerpdf::text::ParagraphStyle;
use rentnerpdf::{Engine, EngineOptions, ErrorCode, RenderInput};

#[test]
fn hello_world_renders_one_page_with_an_embedded_font() {
    let pdf = engine().render(&fixture("ir/hello.json")).expect("render");
    assert!(pdf.starts_with(b"%PDF-"));
    assert_eq!(page_count(&pdf), 1);
    assert!(
        contains(&pdf, "/FontFile2"),
        "TrueType font program embedded"
    );
    assert!(contains(&pdf, "Hello world"), "title in the metadata");
}

#[test]
fn rendering_is_deterministic_across_renders_and_engines() {
    let (json, assets) = fixture_input("ir/contract");
    let input = || RenderInput::new(&json).with_assets(assets.clone());
    let first = engine().render(input()).expect("render");
    let second = engine().render(input()).expect("render");
    let engine = engine();
    assert_eq!(first, second);
    assert_eq!(
        engine.render(input()).expect("render"),
        engine.render(input()).expect("render")
    );
}

#[test]
fn contract_fixture_uses_every_page_setting() {
    let (json, assets) = fixture_input("ir/contract");
    let output = engine()
        .render_detailed(RenderInput::new(&json).with_assets(assets))
        .expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    assert_eq!(output.page_count, 3);
    let pdf = output.pdf;
    assert_eq!(page_count(&pdf), 3);
    // A5 landscape, custom size and the A4 default.
    assert!(contains(&pdf, "/MediaBox[0 0 595.28 419.53]"));
    assert!(contains(&pdf, "/MediaBox[0 0 300 200]"));
    assert!(contains(&pdf, "/MediaBox[0 0 595.28 841.89]"));
}

#[test]
fn overflowing_text_continues_on_new_pages_of_the_same_size() {
    // 18 pt per line: an A5 page (595.28 pt) holds 33 lines.
    let lines = vec!["Line"; 100].join("\\n");
    let input = format!(
        r#"{{"v":1,"pages":[{{"size":"A5","children":[{{"t":"text","text":"{lines}"}}]}}]}}"#
    );
    let pdf = engine().render(input.as_bytes()).expect("render");
    assert_eq!(page_count(&pdf), 4);
}

#[test]
fn long_paragraphs_wrap_to_the_page_width_and_continue_on_new_pages() {
    let words = vec!["Rechnungsposition"; 400].join(" ");
    let style = ParagraphStyle {
        max_width: 419.53,
        ..ParagraphStyle::default()
    };
    let lines = engine()
        .layout_paragraph(&words, &style)
        .expect("layout")
        .lines()
        .len();
    // 18 pt per line: an A5 page (595.28 pt) holds 33 lines.
    assert!(lines > 33, "{lines} lines");
    let input = format!(
        r#"{{"v":1,"pages":[{{"size":"A5","children":[{{"t":"text","text":"{words}"}}]}}]}}"#
    );
    let pdf = engine().render(input.as_bytes()).expect("render");
    assert_eq!(page_count(&pdf), lines.div_ceil(33));
}

#[test]
fn pages_without_text_need_no_font() {
    let engine = Engine::new(EngineOptions::default()).expect("engine without fonts");
    let pdf = engine
        .render(br#"{"v":1,"pages":[{},{"children":[{"t":"view"}]}]}"#)
        .expect("render");
    assert_eq!(page_count(&pdf), 2);
}

#[test]
fn text_without_a_font_reports_the_node() {
    let engine = Engine::new(EngineOptions::default()).expect("engine without fonts");
    let error = engine
        .render(&fixture("ir/hello.json"))
        .expect_err("no font");
    assert_error(&error, ErrorCode::FontNotFound, "pages[0].children[0]");
}

#[test]
fn invalid_font_bytes_are_rejected_at_registration() {
    let error = Engine::new(EngineOptions {
        fonts: vec![b"not a font".to_vec()],
        ..EngineOptions::default()
    })
    .err()
    .expect("invalid font");
    assert_eq!(error.code(), ErrorCode::UnsupportedFont);
}

#[test]
fn engine_can_be_shared_across_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Engine>();

    let engine = std::sync::Arc::new(engine());
    let input = fixture("ir/hello.json");
    let expected = engine.render(&input).expect("render");
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let engine = engine.clone();
            let input = input.clone();
            std::thread::spawn(move || engine.render(&input).expect("render"))
        })
        .collect();
    for handle in handles {
        assert_eq!(handle.join().expect("thread"), expected);
    }
}

/// The PDF of boxes with `classes`.
fn boxes(classes: &[&str]) -> Vec<u8> {
    let boxes: Vec<String> = classes
        .iter()
        .map(|class| format!(r#"{{"t":"view","className":"{class}"}}"#))
        .collect();
    let json = format!(
        r#"{{"v":1,"pages":[{{"children":[{}]}}]}}"#,
        boxes.join(",")
    );
    engine().render(json.as_bytes()).expect("render")
}

#[test]
fn boxes_of_one_style_share_the_colors_of_their_gradient() {
    let count = |classes: &[&str], object: &str| {
        let pdf = boxes(classes);
        assert!(!contains(&pdf, "/FunctionType 4"), "no PostScript");
        String::from_utf8_lossy(&pdf).matches(object).count()
    };
    let colors = "from-red-500 to-blue-500";
    for (class, shading) in [
        ("bg-linear-to-br", "/ShadingType 2"),
        ("bg-radial", "/ShadingType 3"),
        ("bg-conic", "/ShadingType 6"),
    ] {
        let sizes = ["h-10 w-20", "h-20 w-10", "h-10 w-20 rounded"]
            .map(|size| format!("{size} {class} {colors}"));
        assert_eq!(count(&sizes.each_ref().map(String::as_str), shading), 1);
        let other = format!("h-10 {class} from-red-500 to-green-500");
        assert_eq!(count(&[&sizes[0], &other], shading), 2, "{class}");
    }
}

#[test]
fn boxes_of_one_size_share_their_shadow() {
    let count = |classes: &[&str]| {
        let pdf = boxes(classes);
        let text = String::from_utf8_lossy(&pdf);
        assert!(!text.contains("/Subtype/Image") && !text.contains("/Subtype /Image"));
        let meshes = text.matches("/ShadingType 5").count();
        assert_eq!(text.matches("/S/Luminosity").count(), meshes);
        meshes
    };
    // The place, the color and the opacity do not matter.
    let equal = [
        "h-10 w-20 rounded shadow-[0_2px_8px_black]",
        "mt-[3.3pt] ml-[7.7pt] h-10 w-20 rounded bg-white shadow-[4px_2px_8px_red]",
        "ml-[70.1pt] h-10 w-20 rounded opacity-50 shadow-[0_2px_8px_black]/20",
    ];
    assert_eq!(count(&equal), 1);
    assert_eq!(count(&[equal[0], "h-10 w-20 shadow-[0_2px_8px_black]"]), 2);
    assert_eq!(count(&[equal[0], "h-10 w-20 rounded shadow-[0_0_9px]"]), 2);
    let inset = "h-10 w-20 rounded inset-shadow-[0_2px_8px_black]";
    assert_eq!(count(&[inset, inset]), 1);
    // Rings and sharp shadows are plain shapes.
    assert_eq!(
        count(&["h-10 w-20 ring-2 inset-ring shadow-[4px_4px_black]"]),
        0
    );
}
