//! App themes through the engine (D-22): `@theme` tokens from app CSS and
//! the sibling packages' `theme.css`, scopes, JS overrides, the root font
//! size and `INVALID_THEME` warnings, checked in the PDF content streams.

mod common;

use common::{fixture, noto_sans, page_contents};
use rentnerpdf::{
    DEFAULT_THEME_SCOPE, Engine, EngineOptions, RenderOutput, ThemeOptions, ThemeStylesheet,
    WarningCode,
};

fn themed_engine(theme: ThemeOptions, strict: bool) -> Engine {
    Engine::new(EngineOptions {
        fonts: vec![noto_sans("NotoSans-Regular.ttf")],
        strict,
        theme,
        ..EngineOptions::default()
    })
    .expect("a theme never fails engine creation")
}

fn css(path: &str) -> String {
    String::from_utf8(fixture(path)).expect("UTF-8 CSS")
}

/// A page with one view of class `classes`.
fn render(engine: &Engine, classes: &str) -> RenderOutput {
    let ir = format!(
        r#"{{"v":1,"pages":[{{"children":[{{"t":"view","className":"h-10 {classes}"}}]}}]}}"#
    );
    engine
        .render_detailed(ir.as_bytes())
        .unwrap_or_else(|error| panic!("render failed: {error}"))
}

/// The fill colors (`r g b rg`) on the first page, as hex.
fn fills(output: &RenderOutput) -> Vec<String> {
    let contents = page_contents(&output.pdf);
    let tokens: Vec<&str> = contents[0].split_whitespace().collect();
    tokens
        .windows(4)
        .filter(|window| window[3] == "rg")
        .map(|window| {
            let channel = |text: &str| {
                let value: f32 = text.parse().expect("numeric operand");
                (value * 255.0).round() as u8
            };
            format!(
                "#{:02x}{:02x}{:02x}",
                channel(window[0]),
                channel(window[1]),
                channel(window[2])
            )
        })
        .collect()
}

#[test]
fn app_tokens_and_sibling_tokens_render() {
    let theme = ThemeOptions {
        stylesheets: vec![
            ThemeStylesheet::new(css("themes/tanstack-dummy-styles.css"))
                .with_source("web/src/styles.css"),
            ThemeStylesheet::new(css("themes/rentner-table/theme.css")),
        ],
        ..ThemeOptions::default()
    };
    let engine = themed_engine(theme, true);
    assert!(
        engine.theme_warnings().is_empty(),
        "{:?}",
        engine.theme_warnings()
    );
    // The app's `--color-primary`, and RentnerTable's accent that falls back to it.
    assert_eq!(fills(&render(&engine, "bg-primary")), ["#2563eb"]);
    assert_eq!(fills(&render(&engine, "bg-rentner-accent")), ["#2563eb"]);
    // The dark UI default of `--rentner-surface` becomes white paper.
    assert_eq!(fills(&render(&engine, "bg-rentner-surface")), ["#ffffff"]);
}

#[test]
fn without_a_theme_app_tokens_are_invalid_values() {
    let engine = themed_engine(ThemeOptions::default(), false);
    let output = render(&engine, "bg-primary");
    assert_eq!(output.warnings.len(), 1);
    assert_eq!(output.warnings[0].code(), WarningCode::InvalidValue);
}

#[test]
fn scopes_and_js_overrides_win() {
    let css = "
        @theme { --color-brand: #000001; }
        :root { --rentner-surface: #181a1f; }
        .pdf { --rentner-surface: #fdfdfd; }
    ";
    let theme = ThemeOptions {
        stylesheets: vec![ThemeStylesheet::new(css).with_scopes([".pdf"])],
        variables: vec![("--color-brand".into(), "#0f766e".into())],
        ..ThemeOptions::default()
    };
    let engine = themed_engine(theme, true);
    assert_eq!(fills(&render(&engine, "bg-brand")), ["#0f766e"]);
    assert_eq!(
        fills(&render(&engine, "bg-(--rentner-surface)")),
        ["#fdfdfd"]
    );
    assert_eq!(DEFAULT_THEME_SCOPE, ".rentner-pdf");
    assert_eq!(ThemeStylesheet::new("").scopes, [DEFAULT_THEME_SCOPE]);
}

#[test]
fn the_root_font_size_scales_rem() {
    let theme = ThemeOptions {
        root_font_size: Some(20.0),
        ..ThemeOptions::default()
    };
    let engine = themed_engine(theme, true);
    // `h-10` is 2.5rem = 50 px = 37.5 pt; the view's rectangle shows it.
    let output = render(&engine, "bg-black");
    let contents = page_contents(&output.pdf);
    assert!(
        contents[0].contains(" 0 37.5 l"),
        "a 37.5 pt tall rectangle: {}",
        contents[0]
    );
}

#[test]
fn broken_themes_warn_and_never_fail() {
    let theme = ThemeOptions {
        stylesheets: vec![
            ThemeStylesheet::new("@theme { --color-brand: not-a-color; --color-ok: #123456; /*")
                .with_source("pdf.css"),
        ],
        variables: vec![("brand".into(), "#fff".into())],
        root_font_size: Some(-3.0),
    };
    // `strict` covers class and value errors only; theme problems stay warnings.
    let engine = themed_engine(theme, true);
    let warnings = engine.theme_warnings();
    assert!(
        warnings
            .iter()
            .all(|warning| warning.code() == WarningCode::InvalidTheme)
    );
    let paths: Vec<&str> = warnings
        .iter()
        .filter_map(|warning| warning.path())
        .collect();
    assert_eq!(
        paths,
        // Unterminated comment and block, the bad name, the bad color.
        [
            "rootFontSize",
            "pdf.css",
            "pdf.css",
            "theme.variables",
            "pdf.css"
        ],
        "{warnings:#?}"
    );
    assert_eq!(fills(&render(&engine, "bg-ok")), ["#123456"]);
}
