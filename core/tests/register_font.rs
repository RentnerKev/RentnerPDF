//! Registering fonts after the engine was created (Phase 7a lifecycle):
//! later renders see the font, renders that started keep their font set,
//! the default family stays, and concurrent renders stay deterministic.
mod common;

use common::{contains, default_engine, engine_with, fixture, noto_sans, noto_sans_family};
use rentnerpdf::{
    CacheOptions, Engine, EngineOptions, ErrorCode, Limits, RenderInput, WarningCode,
};

/// Hebrew text, which the bundled Noto Sans does not cover, next to Latin.
const MIXED: &str =
    r#"{"v":1,"pages":[{"children":[{"t":"text","text":"Rechnung"},{"t":"text","text":"שלום"}]}]}"#;

/// Latin text only.
const LATIN: &str = r#"{"v":1,"pages":[{"children":[{"t":"text","text":"Rechnung"}]}]}"#;

fn hebrew() -> Vec<u8> {
    fixture("fonts/NotoSansHebrew-Regular.ttf")
}

fn missing_glyphs(engine: &Engine, json: &str) -> usize {
    engine
        .render_detailed(json.as_bytes())
        .expect("render")
        .warnings
        .iter()
        .filter(|warning| warning.code() == WarningCode::MissingGlyph)
        .count()
}

#[test]
fn a_registered_font_reaches_later_renders() {
    let engine = default_engine();
    assert_eq!(missing_glyphs(&engine, MIXED), 1);
    engine.register_font(hebrew()).expect("valid font");
    assert_eq!(missing_glyphs(&engine, MIXED), 0);
    let pdf = engine.render(MIXED.as_bytes()).expect("render");
    assert!(contains(&pdf, "NotoSansHebrew"));
    assert_eq!(engine.faces().len(), 5);
    assert_eq!(engine.faces()[4].family(), "Noto Sans Hebrew");
}

#[test]
fn a_font_the_document_does_not_use_changes_no_byte() {
    let engine = default_engine();
    let before = engine.render(LATIN.as_bytes()).expect("before");
    engine.register_font(hebrew()).expect("valid font");
    assert!(engine.render(LATIN.as_bytes()).expect("after") == before);
}

#[test]
fn a_render_pinned_to_an_earlier_font_set_keeps_it() {
    let engine = default_engine();
    let before = engine.render(MIXED.as_bytes()).expect("before");
    let fonts = engine.fonts();
    engine.register_font(hebrew()).expect("valid font");
    assert_ne!(engine.fonts(), fonts);
    let pinned = engine
        .render(RenderInput::new(MIXED.as_bytes()).with_fonts(fonts.clone()))
        .expect("pinned");
    assert!(pinned == before, "the pinned render ignores the new font");
    assert_eq!(fonts.faces().len(), 4);
    let current = engine.render(MIXED.as_bytes()).expect("current");
    assert!(current != before);
}

#[test]
fn shaping_caches_follow_the_active_engine_and_font_snapshot() {
    fn engine(font: Vec<u8>) -> Engine {
        Engine::new(EngineOptions {
            default_fonts: vec![font],
            cache: CacheOptions {
                max_shaped_runs: 0,
                ..CacheOptions::default()
            },
            ..EngineOptions::default()
        })
        .expect("engine")
    }

    let regular = engine(noto_sans("NotoSans-Regular.ttf"));
    let other = engine(fixture("fonts/OpenSans-Variable-Subset.ttf"));
    let before = regular.render(LATIN.as_bytes()).expect("regular");
    let other_pdf = other.render(LATIN.as_bytes()).expect("other engine");
    assert_ne!(before, other_pdf);
    assert_eq!(
        regular.render(LATIN.as_bytes()).expect("regular again"),
        before
    );

    let earlier = regular.fonts();
    regular
        .register_font(noto_sans("NotoSans-Bold.ttf"))
        .expect("valid font");
    let current = regular.render(LATIN.as_bytes()).expect("replacement");
    assert_ne!(before, current);
    let pinned = regular
        .render(RenderInput::new(LATIN.as_bytes()).with_fonts(earlier))
        .expect("pinned after current");
    assert_eq!(pinned, before);
    assert_eq!(
        regular
            .render(LATIN.as_bytes())
            .expect("current after pinned"),
        current
    );
}

#[test]
fn font_sets_of_another_engine_are_refused() {
    let engine = default_engine();
    let other = default_engine();
    let error = engine
        .render(RenderInput::new(LATIN.as_bytes()).with_fonts(other.fonts()))
        .expect_err("foreign font set");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert!(error.message().contains("another engine"), "{error}");
}

#[test]
fn later_fonts_never_change_the_default_family() {
    // Open Sans covers this text; text without a family stays in the
    // bundled default family all the same.
    let open_sans = || fixture("fonts/OpenSans-Variable-Subset.ttf");
    let regular = r#"{"v":1,"pages":[{"children":[{"t":"text","text":"Regular"}]}]}"#;
    let engine = default_engine();
    let before = engine.render(regular.as_bytes()).expect("before");
    engine.register_font(open_sans()).expect("valid font");
    let after = engine.render(regular.as_bytes()).expect("after");
    assert!(after == before);
    assert!(contains(&after, "NotoSans-Regular") && !contains(&after, "OpenSans"));

    // An engine created without any font takes its first registered font.
    let empty = Engine::new(EngineOptions::default()).expect("engine");
    empty.register_font(open_sans()).expect("valid font");
    empty
        .register_font(noto_sans("NotoSans-Regular.ttf"))
        .expect("valid font");
    let pdf = empty.render(regular.as_bytes()).expect("render");
    assert!(contains(&pdf, "OpenSans") && !contains(&pdf, "NotoSans-Regular"));
}

#[test]
fn a_later_user_family_replaces_the_bundled_one_of_the_same_name() {
    let engine = default_engine();
    let regular = engine.render(LATIN.as_bytes()).expect("bundled");
    assert!(contains(&regular, "NotoSans-Regular"));
    // A user "Noto Sans" family with only the bold face hides the bundled
    // family, so normal-weight text now gets the bold face.
    engine
        .register_font(noto_sans("NotoSans-Bold.ttf"))
        .expect("valid font");
    let replaced = engine.render(LATIN.as_bytes()).expect("replaced");
    assert!(contains(&replaced, "NotoSans-Bold") && !contains(&replaced, "NotoSans-Regular"));
}

#[test]
fn a_failed_registration_leaves_the_fonts_unchanged() {
    let engine = default_engine();
    let fonts = engine.fonts();
    let error = engine
        .register_font(b"not a font".to_vec())
        .expect_err("invalid font");
    assert_eq!(error.code(), ErrorCode::UnsupportedFont);
    assert_eq!(engine.fonts(), fonts);
}

#[test]
fn renders_while_fonts_are_registered_see_one_font_set_or_the_other() {
    let reference = default_engine();
    let without = reference.render(MIXED.as_bytes()).expect("without");
    reference.register_font(hebrew()).expect("valid font");
    let with = reference.render(MIXED.as_bytes()).expect("with");
    assert!(with != without);

    for _ in 0..4 {
        let engine = default_engine();
        let outputs = std::thread::scope(|scope| {
            let renders: Vec<_> = (0..6)
                .map(|_| scope.spawn(|| engine.render(MIXED.as_bytes()).expect("render")))
                .collect();
            scope.spawn(|| engine.register_font(hebrew()).expect("valid font"));
            renders
                .into_iter()
                .map(|render| render.join().expect("render thread"))
                .collect::<Vec<_>>()
        });
        for pdf in outputs {
            assert!(
                pdf == without || pdf == with,
                "a render saw a partial font set"
            );
        }
        assert!(engine.render(MIXED.as_bytes()).expect("after") == with);
    }
}

/// Latin text and text for the Hebrew and the variable font.
const FAMILIES: &str = r#"{"v":1,"pages":[{"children":[{"t":"text","text":"Rechnung שלום"},{"t":"text","text":"Settings: Light","className":"font-[Open_Sans] font-semibold"},{"t":"text","text":"你好","className":"font-[Noto_Sans_SC]"}]}]}"#;

#[test]
fn web_fonts_give_the_same_pdf_as_the_fonts_inside() {
    let plain = [
        "NotoSansHebrew-Regular.ttf",
        "OpenSans-Variable-Subset.ttf",
        "NotoSansSC-Subset.otf",
    ];
    let packed = [
        "web/NotoSansHebrew-Regular.woff2",
        "web/OpenSans-Variable-Subset.woff2",
        "web/NotoSansSC-Subset.woff2",
    ];
    let fonts = |names: [&str; 3]| names.map(|name| fixture(&format!("fonts/{name}"))).to_vec();
    let render = |engine: &Engine| engine.render(FAMILIES.as_bytes()).expect("render");
    let expected = render(&engine_with(fonts(plain), noto_sans_family()));
    for font in ["NotoSansHebrew", "OpenSans", "NotoSansSC"] {
        assert!(contains(&expected, font), "{font}");
    }
    assert!(render(&engine_with(fonts(packed), noto_sans_family())) == expected);

    let engine = default_engine();
    for font in fonts(packed) {
        engine.register_font(font).expect("valid font");
    }
    let registered = default_engine();
    for font in fonts(plain) {
        registered.register_font(font).expect("valid font");
    }
    assert!(render(&engine) == render(&registered));
}

#[test]
fn damaged_web_fonts_are_refused_by_name() {
    let engine = default_engine();
    let mut font = fixture("fonts/web/NotoSansHebrew-Regular.woff2");
    font.truncate(1000);
    let error = engine.register_font(font).expect_err("cut");
    assert_eq!(error.code(), ErrorCode::UnsupportedFont);
    assert_eq!(error.message(), "font 4 is a damaged WOFF2 file");

    let error = engine
        .register_font(b"wOFF".to_vec())
        .expect_err("no tables");
    assert_eq!(error.message(), "font 4 is a damaged WOFF file");
    assert_eq!(engine.faces().len(), 4);
}

#[test]
fn the_font_limit_holds_for_the_unpacked_font() {
    let font = fixture("fonts/web/OpenSans-Variable-Subset.woff2");
    let limits = Limits {
        max_font_bytes: font.len(),
        ..Limits::default()
    };
    let error = Engine::new(EngineOptions {
        fonts: vec![font],
        limits,
        ..EngineOptions::default()
    })
    .err()
    .expect("larger than the limit");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
    let message = error.message();
    assert!(
        message.starts_with("font 0 has ") && message.contains(" bytes when it is unpacked"),
        "{message}"
    );
}
