#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use rentnerpdf_spike_classname_tailwind::{
    Color, CssWarning, Length, Limits, LineHeight, NodeContext, StyleEngine, Theme,
    ThemeCssOptions, ThemeOp, ThemeOptions, ThemeWarning, read_theme_css,
};

const RENTNER_TABLE: &str = include_str!("fixtures/rentner-table-theme.css");
const TANSTACK_DUMMY: &str = include_str!("fixtures/tanstack-dummy-styles.css");

fn hex(color: Option<Color>) -> String {
    match color {
        Some(Color::Rgba(rgba)) => rgba.to_hex(),
        other => panic!("expected a color, got {other:?}"),
    }
}

fn bg(theme: &Theme, class: &str) -> String {
    let engine = StyleEngine::new(theme.clone());
    let resolved = engine.parse_uncached(class);
    assert!(
        resolved.warnings().is_empty(),
        "{class}: {:?}",
        resolved.warnings()
    );
    hex(resolved.compute(&NodeContext::default()).background_color)
}

#[test]
fn tailwind_default_theme_is_complete() {
    let theme = Theme::tailwind_default(ThemeOptions::default());
    assert_eq!(theme.color_count(), 288);
    assert_eq!(theme.spacing(), Some(Length::pt(3.0)));
    assert_eq!(theme.text("sm").unwrap().size, Length::pt(10.5));
    let Some(LineHeight::Multiplier(line_height)) = theme.text("xs").unwrap().line_height else {
        panic!("calc() line height");
    };
    assert!((line_height - 4.0 / 3.0).abs() < 1e-6);
    assert_eq!(theme.font_weight("semibold"), Some(600));
    assert_eq!(theme.tracking("tighter"), Some(Length::em(-0.05)));
    assert_eq!(theme.radius("xl"), Some(Length::pt(9.0)));
    assert_eq!(theme.container("7xl"), Some(Length::pt(960.0)));
    assert_eq!(theme.default_radius(), Some(Length::pt(3.0)));
    // `--theme(--font-sans, initial)` resolves like var().
    assert!(
        theme
            .var("--default-font-family")
            .unwrap()
            .contains("Segoe UI")
    );
}

#[test]
fn reader_handles_tailwind_syntax() {
    let css = r#"
        @import "tailwindcss" source(none);
        @import url('./tokens.css') layer(theme);
        /* comment with { braces } */
        @custom-variant hocus (&:hover, &:focus);
        @source "../node_modules/@my/lib/**/*.js";
        @utility tab-4 { tab-size: 4; }
        @theme default inline reference {
            --color-*: initial;
            --color-brand: oklch(55% 0.12 190);
            --font-display: "Inter Display", sans-serif;
            @keyframes wiggle { 0%, 100% { transform: rotate(-3deg); } }
            --animate-wiggle: wiggle 1s ease-in-out infinite;
            color: red;
        }
        .card { --rentner-accent: #ff0000; }
        @layer base { :root { --rentner-accent: #2563eb !important; } }
        @media print { html { --rentner-border: #000000; } }
        @media (min-width: 40rem) { :root { --rentner-border: #ffffff; } }
    "#;
    let read = read_theme_css(css, &ThemeCssOptions::default());
    assert_eq!(read.imports, vec!["tailwindcss", "./tokens.css"]);
    assert_eq!(
        read.theme_ops[0],
        ThemeOp::ResetNamespace {
            prefix: "--color-".into()
        }
    );
    assert_eq!(read.theme_ops.len(), 4);
    assert_eq!(
        read.tokens,
        vec![
            ("--rentner-accent".to_owned(), "#2563eb".to_owned()),
            ("--rentner-border".to_owned(), "#000000".to_owned()),
        ]
    );
    assert_eq!(
        read.warnings,
        vec![CssWarning::IgnoredDeclaration {
            name: "color".into()
        }]
    );
}

#[test]
fn namespace_reset_removes_default_palette() {
    let base = Theme::tailwind_default(ThemeOptions::default());
    let result = base.extend_with_css(
        "@theme { --color-*: initial; --color-ink: #111827; }",
        &ThemeCssOptions::default(),
    );
    assert_eq!(result.theme.color_count(), 1);
    assert!(result.theme.color("red-500").is_none());
    let result = base.extend_with_css(
        "@theme { --*: initial; --spacing: 4px; }",
        &ThemeCssOptions::default(),
    );
    assert_eq!(result.theme.color_count(), 0);
    assert_eq!(result.theme.spacing(), Some(Length::pt(3.0)));
}

#[test]
fn sibling_tokens_resolve_with_paper_defaults() {
    let base = Theme::rentnerpdf_default(ThemeOptions::default());
    let result = base.extend_with_css(
        &format!("{TANSTACK_DUMMY}\n{RENTNER_TABLE}"),
        &ThemeCssOptions::default(),
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
    assert_eq!(result.imports.len(), 9);
    let theme = result.theme;
    // --color-rentner-accent: var(--rentner-accent, var(--color-primary, #13ecd6))
    assert_eq!(bg(&theme, "bg-rentner-accent"), "#2563eb");
    // Paper defaults from the engine beat the sibling packages' dark fallbacks.
    assert_eq!(bg(&theme, "bg-rentner-surface"), "#ffffff");
    assert_eq!(bg(&theme, "bg-rentner-foreground"), "#111827");
    // Without paper tokens the dark web default would leak into the PDF.
    let plain = Theme::tailwind_default(ThemeOptions::default())
        .extend_with_css(
            &format!("{TANSTACK_DUMMY}\n{RENTNER_TABLE}"),
            &ThemeCssOptions::default(),
        )
        .theme;
    assert_eq!(bg(&plain, "bg-rentner-surface"), "#181a1f");
    assert_eq!(bg(&theme, "bg-primary"), "#2563eb");
    assert_eq!(
        theme.spacing_named("rentner-control-md"),
        Some(Length::pt(33.0))
    );
}

#[test]
fn scope_selector_overrides_root_tokens() {
    let css = r"
        :root { --rentner-surface: #181a1f; --rentner-accent: #13ecd6; }
        .rentner-pdf { --rentner-surface: #fdfdfd; }
    ";
    let base = Theme::rentnerpdf_default(ThemeOptions::default());
    let with_root = base.extend_with_css(
        &format!("{RENTNER_TABLE}\n{css}"),
        &ThemeCssOptions::default(),
    );
    assert_eq!(bg(&with_root.theme, "bg-rentner-surface"), "#181a1f");
    let scoped = base.extend_with_css(
        &format!("{RENTNER_TABLE}\n{css}"),
        &ThemeCssOptions {
            scopes: vec![".rentner-pdf".into()],
            ..ThemeCssOptions::default()
        },
    );
    assert_eq!(bg(&scoped.theme, "bg-rentner-surface"), "#fdfdfd");
    assert_eq!(bg(&scoped.theme, "bg-rentner-accent"), "#13ecd6");
}

#[test]
fn js_overrides_win() {
    let base = Theme::rentnerpdf_default(ThemeOptions::default());
    let (theme, warnings) = base.with_overrides(&[
        ("--color-brand", "rgb(15 118 110)"),
        ("--rentner-surface", "#fafafa"),
    ]);
    assert!(warnings.is_empty());
    assert_eq!(bg(&theme, "bg-brand"), "#0f766e");
    assert_eq!(bg(&theme, "bg-(--rentner-surface)"), "#fafafa");
}

#[test]
fn bad_tokens_and_cycles_warn() {
    let base = Theme::tailwind_default(ThemeOptions::default());
    let result = base.extend_with_css(
        r"@theme {
            --color-broken: url(evil.png);
            --spacing-loop: var(--spacing-loop2);
            --spacing-loop2: var(--spacing-loop);
            --color-missing: var(--nope);
        }",
        &ThemeCssOptions::default(),
    );
    let warnings = result.warnings;
    assert!(warnings.contains(&ThemeWarning::InvalidToken {
        name: "--color-broken".into(),
        value: "url(evil.png)".into()
    }));
    assert!(
        warnings
            .iter()
            .any(|warning| matches!(warning, ThemeWarning::CyclicVariable { .. }))
    );
    assert!(warnings.iter().any(|warning| matches!(warning, ThemeWarning::UndefinedVariable { missing, .. } if missing == "--nope")));
    // The rest of the theme still works.
    assert!(result.theme.color("red-500").is_some());
}

#[test]
fn limits_and_garbage_never_panic() {
    let limits = Limits {
        max_css_bytes: 256,
        max_css_declarations: 3,
        ..Limits::default()
    };
    let options = ThemeCssOptions {
        limits,
        ..ThemeCssOptions::default()
    };
    let read = read_theme_css(&"@theme { --color-a: red; }".repeat(50), &options);
    assert!(
        read.warnings
            .iter()
            .any(|warning| matches!(warning, CssWarning::InputTooLarge { .. }))
    );
    assert!(
        read.warnings
            .iter()
            .any(|warning| matches!(warning, CssWarning::TooManyDeclarations { .. }))
    );
    for garbage in [
        "@theme {",
        "@theme { --a: (;",
        "/* open",
        "}}}}",
        "@layer a { @layer b { @layer c {",
        ":root { --x: 'unterminated }",
        "@import",
        "@theme { --x: var(--x); }",
        "\u{0}\u{ffff}@theme{--color-a:#fff}",
    ] {
        let _ = read_theme_css(garbage, &ThemeCssOptions::default());
        let _ = Theme::tailwind_default(ThemeOptions::default())
            .extend_with_css(garbage, &ThemeCssOptions::default());
    }
}
