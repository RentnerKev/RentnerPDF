//! `UNREGISTERED_FONT`: text that asks for a font family without a font.

mod common;

use common::{default_engine, engine_options, fixture, noto_sans_family};
use rentnerpdf::{Engine, EngineOptions, RenderInput, Warning, WarningCode};

/// An engine with Open Sans, Noto Sans Hebrew and Noto Sans, in this order.
fn engine() -> Engine {
    Engine::new(EngineOptions {
        fonts: vec![
            fixture("fonts/OpenSans-Variable-Subset.ttf"),
            fixture("fonts/NotoSansHebrew-Regular.ttf"),
        ],
        default_fonts: noto_sans_family(),
        ..EngineOptions::default()
    })
    .expect("engine")
}

fn document(children: &str) -> String {
    format!(r#"{{"v":1,"pages":[{{"children":[{children}]}}]}}"#)
}

fn font_warnings(engine: &Engine, json: &str, assets: Vec<Vec<u8>>) -> Vec<Warning> {
    let input = RenderInput::new(json.as_bytes()).with_assets(assets);
    let output = engine.render_detailed(input).expect("render");
    assert!(
        output
            .warnings
            .iter()
            .all(|warning| warning.code() == WarningCode::UnregisteredFont),
        "{:?}",
        output.warnings
    );
    output.warnings
}

fn warnings(children: &str) -> Vec<Warning> {
    font_warnings(&engine(), &document(children), Vec::new())
}

#[test]
fn a_family_without_a_font_names_what_is_registered() {
    let warnings = warnings(r#"{"t":"text","className":"font-['Inter']","text":"a"}"#);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].path(), Some("pages[0].children[0]"));
    assert_eq!(
        warnings[0].message(),
        "no font of the family `Inter` is registered, so the text uses `Open Sans`; \
         registered families: `Open Sans` (300–800), `Noto Sans Hebrew` (400), `Noto Sans` (400, 700)"
    );
    assert_eq!(warnings[0].suggestion(), None);
}

#[test]
fn list_markers_warn_at_their_item_before_the_text_after_it() {
    let list = |marker: &str, class: &str| {
        document(&format!(
            r#"{{"t":"view","role":"list","className":"{marker}","children":[{{"t":"text","role":"listitem","text":"a"}},{{"t":"text","role":"listitem","className":"list-none {class}","text":"日"}}]}}"#
        ))
    };
    let item = Some("pages[0].children[0].children[0]");
    let family = list("list-decimal marker:font-['Inter']", "font-['Inter']").replace('日', "a");
    let warnings = font_warnings(&engine(), &family, Vec::new());
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].path(), item);
    let output = engine().render_detailed(list("list-['日']", "").as_bytes());
    let warnings = output.expect("render").warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].code(), WarningCode::MissingGlyph);
    assert_eq!(warnings[0].path(), item);
}

#[test]
fn a_misspelled_family_has_a_suggestion() {
    for (class, suggestion) in [
        ("font-['Open_Sanz']", "Open Sans"),
        ("font-['OpenSans']", "Open Sans"),
        ("font-['noto_sans_hebrw']", "Noto Sans Hebrew"),
    ] {
        let warnings = warnings(&format!(
            r#"{{"t":"text","className":"{class}","text":"a"}}"#
        ));
        assert_eq!(warnings.len(), 1, "{class}: {warnings:?}");
        assert_eq!(warnings[0].suggestion(), Some(suggestion), "{class}");
    }
}

#[test]
fn lists_with_a_registered_family_or_the_sans_serif_font_do_not_warn() {
    for class in [
        "",
        "font-sans",
        "font-bold",
        "font-['Open_Sans']",
        "font-['open_sans']",
        "font-['Inter','Noto_Sans']",
        "font-['Inter',sans-serif,'Noto_Sans_Hebrew']",
        "font-[sans-serif]",
        "font-[system-ui,'Inter']",
    ] {
        let warnings = warnings(&format!(
            r#"{{"t":"text","className":"{class}","text":"a"}}"#
        ));
        assert!(warnings.is_empty(), "{class}: {warnings:?}");
    }
}

#[test]
fn serif_and_mono_need_a_font_of_their_own() {
    for (class, family) in [
        ("font-serif", "`serif`"),
        ("font-mono", "`monospace`"),
        ("font-[cursive]", "`cursive`"),
        ("font-['Inter',sans-serif]", "`Inter`"),
    ] {
        let warnings = warnings(&format!(
            r#"{{"t":"text","className":"{class}","text":"a"}}"#
        ));
        assert_eq!(warnings.len(), 1, "{class}: {warnings:?}");
        assert!(warnings[0].message().contains(family), "{warnings:?}");
    }
}

#[test]
fn a_family_warns_once_at_its_first_text() {
    let warnings = warnings(
        r#"
        {"t":"view","className":"font-['Inter']","children":[]},
        {"t":"text","text":["a ",{"t":"span","className":"font-['Inter']","text":["b"]}]},
        {"t":"view","style":{"fontFamily":"inter, serif"},"children":[
            {"t":"text","text":"c"},
            {"t":"text","className":"font-bold text-xl","text":"d"}
        ]},
        {"t":"text","style":{"fontFamily":"Roboto"},"text":"e"}
        "#,
    );
    let found: Vec<_> = warnings
        .iter()
        .map(|warning| (warning.path().unwrap_or_default(), warning.message()))
        .collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, "pages[0].children[1]");
    assert!(found[0].1.contains("`Inter`"), "{found:?}");
    assert_eq!(found[1].0, "pages[0].children[3]");
    assert!(found[1].1.contains("`Roboto`"), "{found:?}");
}

#[test]
fn svg_text_warns_at_its_node_and_shares_the_warning_with_other_text() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40">
        <text y="10" font-family="Inter, sans-serif">a</text>
        <text y="20" style="font-family: 'inter'">b</text>
        <text y="30" font-family="monospace">c</text>
        <text y="40" font-family="sans-serif">d</text>
    </svg>"#
        .to_vec();
    let json = document(
        r#"
        {"t":"text","className":"font-['Inter']","text":"a"},
        {"t":"svg","asset":0},
        {"t":"svg","asset":1},
        {"t":"text","className":"font-mono","text":"b"},
        {"t":"text","className":"font-serif","text":"c"}
        "#,
    );
    let mut other = svg.clone();
    other.push(b'\n');
    let engine = engine();
    // The second render takes the converted SVGs from the cache.
    for _ in 0..2 {
        let warnings = font_warnings(&engine, &json, vec![svg.clone(), other.clone()]);
        let found: Vec<_> = warnings
            .iter()
            .map(|warning| warning.path().unwrap_or_default())
            .collect();
        assert_eq!(
            found,
            [
                "pages[0].children[0]",
                "pages[0].children[1]",
                "pages[0].children[4]",
            ],
            "{warnings:?}"
        );
        assert!(warnings[0].message().contains("`Inter`"));
        assert!(warnings[1].message().contains("`monospace`"));
        assert!(warnings[2].message().contains("`serif`"));
    }
}

#[test]
fn only_generic_names_lose_their_prefix() {
    for (family, named) in [
        ("ui-serif", "`serif`"),
        ("UI-Monospace", "`monospace`"),
        ("ui-Noto Sans", "`ui-Noto Sans`"),
        ("ui-rounded", "`ui-rounded`"),
    ] {
        let warnings = warnings(&format!(
            r#"{{"t":"text","style":{{"fontFamily":"{family}"}},"text":"a"}}"#
        ));
        assert_eq!(warnings.len(), 1, "{family}: {warnings:?}");
        assert!(
            warnings[0].message().contains(&format!("family {named} ")),
            "{warnings:?}"
        );
    }
}

#[test]
fn many_and_long_families_are_cheap() {
    use std::fmt::Write as _;

    // One warning per family, however often the SVG is shown.
    let mut svg =
        String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40">"#);
    for index in 0..2_000 {
        write!(svg, r#"<text font-family="Missing{index:04}">a</text>"#).expect("write");
    }
    svg.push_str("</svg>");
    let long = "x".repeat(16_000);
    let json = document(&format!(
        r#"{{"t":"svg","asset":0}},{{"t":"svg","asset":0}},{{"t":"text","style":{{"fontFamily":"{long}"}},"text":"a"}}"#
    ));
    let warnings = font_warnings(&engine(), &json, vec![svg.into_bytes()]);
    assert_eq!(warnings.len(), 2_001);
    assert_eq!(warnings[0].path(), Some("pages[0].children[0]"));
    assert_eq!(warnings[2_000].path(), Some("pages[0].children[2]"));
    assert_eq!(warnings[2_000].suggestion(), None);
}

#[test]
fn registering_the_font_ends_the_warning() {
    let engine = default_engine();
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="20">
        <text y="10" font-family="Open Sans">a</text></svg>"#;
    let json = document(
        r#"{"t":"svg","asset":0},{"t":"text","className":"font-['Open_Sans']","text":"a"}"#,
    );
    assert_eq!(font_warnings(&engine, &json, vec![svg.to_vec()]).len(), 1);
    engine
        .register_font(fixture("fonts/OpenSans-Variable-Subset.ttf"))
        .expect("register");
    assert!(font_warnings(&engine, &json, vec![svg.to_vec()]).is_empty());
}

#[test]
fn it_stays_a_warning_in_strict_mode() {
    let strict = Engine::new(EngineOptions {
        strict: true,
        ..engine_options()
    })
    .expect("engine");
    let json = document(r#"{"t":"text","className":"font-mono","text":"a"}"#);
    assert_eq!(font_warnings(&strict, &json, Vec::new()).len(), 1);
    // A character without a font still fails, also after such a warning.
    let missing = document(r#"{"t":"text","className":"font-mono","text":"日"}"#);
    let error = strict.render(missing.as_bytes()).expect_err("strict");
    assert_eq!(error.warning(), Some(WarningCode::MissingGlyph));
}

#[test]
fn a_family_with_several_faces_is_listed_once() {
    let warnings = font_warnings(
        &default_engine(),
        &document(r#"{"t":"text","className":"font-['Inter']","text":"a"}"#),
        Vec::new(),
    );
    assert!(
        warnings[0]
            .message()
            .ends_with("registered families: `Noto Sans` (400, 700)"),
        "{warnings:?}"
    );
}
