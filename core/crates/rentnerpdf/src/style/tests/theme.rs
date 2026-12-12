//! The built-in theme and the app theme reader (D-22): Tailwind's
//! `theme.css`, `tailwind.css` and the paper values, then `@theme`, `:root`,
//! scopes, resets and JS overrides in the documented order.

use std::sync::Arc;

use super::{hex, issue, style, system};
use crate::style::StyleSystem;
use crate::style::color::Color;
use crate::style::decl::{LineHeight, Size};
use crate::style::theme::css::{CssIssue, MAX_NESTING, ThemeOp, read_theme_css};
use crate::style::theme::{Theme, ThemeIssue, ThemeOptions, ThemeStylesheet};
use crate::style::units::{Length, UnitContext};
use crate::warning::WarningCode;

const TANSTACK_DUMMY_CSS: &str =
    include_str!("../../../../../../fixtures/themes/tanstack-dummy-styles.css");
const RENTNER_TABLE_THEME_CSS: &str =
    include_str!("../../../../../../fixtures/themes/rentner-table/theme.css");

/// A style system for `options`, with the issues of its theme.
fn themed(options: &ThemeOptions) -> (StyleSystem, Vec<ThemeIssue>) {
    let (theme, issues) = Theme::from_options(options);
    (StyleSystem::with_theme(Arc::new(theme)), issues)
}

/// A style system for stylesheets with the default scope; fails on issues.
fn from_css(stylesheets: &[&str]) -> StyleSystem {
    let (system, issues) = themed(&ThemeOptions {
        stylesheets: stylesheets
            .iter()
            .map(|css| ThemeStylesheet::new(*css))
            .collect(),
        ..ThemeOptions::default()
    });
    assert!(issues.is_empty(), "unexpected theme issues: {issues:?}");
    system
}

fn background(system: &StyleSystem, class: &str) -> String {
    hex(style(system, class).background_color)
}

#[test]
fn cached_builtin_colors_follow_the_effective_theme() {
    let unchanged = from_css(&["@theme { --color-accent: var(--color-red-500); }"]);
    assert_eq!(
        unchanged.theme().color("red-500"),
        system().theme().color("red-500")
    );
    assert_eq!(
        unchanged.theme().color("accent"),
        unchanged.theme().color("red-500")
    );

    let overridden = from_css(&["@theme { --color-accent: var(--color-red-500); }
         .rentner-pdf { --color-red-500: #123456; }"]);
    assert_eq!(background(&overridden, "bg-red-500"), "#123456");
    assert_eq!(background(&overridden, "bg-accent"), "#123456");

    let reset = from_css(&[
        "@theme { --color-red-500: initial; --color-accent: var(--color-red-500, #654321); }",
    ]);
    assert_eq!(reset.theme().color("red-500"), None);
    assert_eq!(background(&reset, "bg-accent"), "#654321");
}

#[test]
fn embedded_theme_files_read_without_problems() {
    let issues = Theme::built_in_issues();
    assert!(issues.is_empty(), "{issues:?}");
    let theme = Theme::rentnerpdf_default(UnitContext::default());
    assert_eq!(theme.spacing(), Some(Length::pt(3.0)));
    assert_eq!(theme.font_weight("semibold"), Some(600));
    assert_eq!(theme.default_radius(), Some(Length::pt(3.0)));
    let Some(families) = theme.font_family("sans") else {
        panic!("--font-sans");
    };
    assert!(families.iter().any(|family| family.as_ref() == "Noto Sans"));
    // `--theme(--font-sans--font-feature-settings, initial)` falls back.
    assert_eq!(
        theme.var("--default-font-feature-settings"),
        Some("initial")
    );
}

#[test]
fn the_tailwind_theme_is_embedded_unchanged() {
    let css = include_str!("../../../../../assets/theme/tailwind-theme.css");
    assert!(css.starts_with("@theme default {\n  --font-sans:"));
    assert!(css.contains("@theme default inline reference {"));
    let read = read_theme_css(css, &[]);
    assert!(read.issues.is_empty());
    assert!(read.root.is_empty(), "Tailwind's theme has no :root tokens");
    assert!(
        read.theme
            .iter()
            .all(|op| matches!(op, ThemeOp::Set { default: true, .. })),
        "every Tailwind default is a `@theme default` variable"
    );
}

#[test]
fn the_shipped_tailwind_css_only_adds_tokens() {
    let read = read_theme_css(crate::style::theme::RENTNERPDF_TAILWIND_CSS, &[]);
    assert!(read.issues.is_empty(), "{:?}", read.issues);
    assert!(read.root.is_empty() && read.scope.is_empty());
    let tailwind = read_theme_css(
        include_str!("../../../../../assets/theme/tailwind-theme.css"),
        &[],
    );
    for op in &read.theme {
        let ThemeOp::Set { name, default, .. } = op else {
            panic!("tailwind.css only sets variables: {op:?}");
        };
        assert!(default, "{name} must be a `@theme default` token");
        assert!(
            !tailwind
                .theme
                .iter()
                .any(|other| matches!(other, ThemeOp::Set { name: other, .. } if other == name)),
            "{name} redefines a Tailwind token"
        );
    }
    let system = system();
    // `--spacing-page: 20mm` gives `p-page`.
    let Some(page) = style(&system, "p-page").padding.top else {
        panic!("p-page");
    };
    assert!((page.pt - 20.0 * 72.0 / 25.4).abs() < 1e-3);
    assert_eq!(background(&system, "bg-paper"), "#ffffff");
    assert_eq!(hex(style(&system, "text-ink").color), "#111827");
    assert_eq!(system.theme().var("--widows-2"), Some("2"));
}

#[test]
fn paper_values_for_the_shared_rentner_tokens() {
    let system = system();
    for (token, expected) in [
        ("--rentner-surface", "#ffffff"),
        ("--rentner-control", "#f9fafb"),
        ("--rentner-foreground", "#111827"),
        ("--rentner-muted", "#6b7280"),
        ("--rentner-border", "#e5e7eb"),
    ] {
        assert_eq!(background(&system, &format!("bg-({token})")), expected);
    }
    // They are plain tokens, not `@theme` colors: no `bg-rentner-surface`.
    assert_eq!(
        issue(&system, "bg-rentner-surface").code,
        WarningCode::InvalidValue
    );
}

#[test]
fn text_sizes_carry_their_pairs_and_containers_resolve() {
    let theme = Theme::rentnerpdf_default(UnitContext::default());
    let Some(base) = theme.text("base") else {
        panic!("--text-base");
    };
    assert_eq!(base.size, Length::pt(12.0));
    assert_eq!(base.line_height, Some(LineHeight::Multiplier(1.5)));
    assert_eq!(
        style(&system(), "max-w-md").max_width,
        Some(Size::Length(Length::pt(28.0 * 12.0)))
    );
    assert_eq!(
        style(&system(), "w-[var(--spacing-page)]").width,
        style(&system(), "w-(--spacing-page)").width
    );
}

#[test]
fn the_reader_keeps_theme_root_and_scope_properties_apart() {
    let read = read_theme_css(
        "/* c */ @import 'x'; .a { --no: 1 } :root, html { --yes: 2; color: red }
         @theme { --t: 3; color: red; @keyframes k { to { opacity: 1 } } }
         @utility u { break-after: avoid; } @media print { :root { --print: 4 } }
         @media screen { :root { --screen: 5 } } @layer base { :host { --layer: 6 } }
         .rentner-pdf { --scope: 7; .nested { --deep: 8 } }
         .pdf  .page, .other { --custom: 9 !important }",
        &[".rentner-pdf", ".pdf .page"],
    );
    let pairs = |entries: &[(String, String)]| {
        entries
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(pairs(&read.root), ["--yes=2", "--print=4", "--layer=6"]);
    assert_eq!(pairs(&read.scope), ["--scope=7", "--custom=9"]);
    assert_eq!(
        read.theme,
        [ThemeOp::Set {
            name: "--t".into(),
            value: "3".into(),
            default: false
        }]
    );
    assert_eq!(
        read.issues,
        [CssIssue::IgnoredDeclaration {
            name: "color".into()
        }]
    );
}

#[test]
fn nested_rules_with_colons_in_their_selectors_are_skipped_whole() {
    let read = read_theme_css(
        ":root { &:where(.print) { --a: 1; } --color-brand: #f00; }
         @theme { &:hover { --b: 2 } --t: 3; div:has(> p) { color: red } --u: 4 }
         .rentner-pdf { & .x:first-child { --c: 5 } --scope: 6 }",
        &[".rentner-pdf"],
    );
    assert_eq!(read.root, [("--color-brand".to_owned(), "#f00".to_owned())]);
    assert_eq!(read.scope, [("--scope".to_owned(), "6".to_owned())]);
    assert_eq!(
        read.theme,
        [
            ThemeOp::Set {
                name: "--t".into(),
                value: "3".into(),
                default: false
            },
            ThemeOp::Set {
                name: "--u".into(),
                value: "4".into(),
                default: false
            },
        ]
    );
    assert!(read.issues.is_empty(), "{:?}", read.issues);
}

#[test]
fn the_reader_understands_theme_options_and_resets() {
    let read = read_theme_css(
        "@theme default inline reference { --a: 1; --b: initial }
         @theme static { --color-*: initial; --*: initial; --font-*: red; --c*: x }
         @media print { @theme { --nested: 1 } }",
        &[],
    );
    assert_eq!(
        read.theme,
        [
            ThemeOp::Set {
                name: "--a".into(),
                value: "1".into(),
                default: true
            },
            ThemeOp::Remove {
                name: "--b".into(),
                default: true
            },
            ThemeOp::Reset {
                namespace: Some("--color".into())
            },
            ThemeOp::Reset { namespace: None },
        ]
    );
    assert_eq!(
        read.issues,
        [
            CssIssue::InvalidReset {
                name: "--font-*".into()
            },
            CssIssue::IgnoredDeclaration {
                name: "--c*".into()
            },
            CssIssue::NestedTheme,
        ]
    );
}

#[test]
fn broken_css_produces_issues_and_keeps_what_was_read() {
    let open_comment = read_theme_css("@theme { --a: 1; /* open", &[]);
    assert!(open_comment.issues.contains(&CssIssue::UnterminatedComment));
    assert_eq!(open_comment.theme.len(), 1);
    let open_block = read_theme_css(":root { --a: 1", &[]);
    assert_eq!(open_block.root.len(), 1);
    assert!(open_block.issues.contains(&CssIssue::UnterminatedBlock));
    let deep = format!(
        "{}:root {{ --deep: 1 }}{}",
        "@layer a { ".repeat(MAX_NESTING + 1),
        " }".repeat(MAX_NESTING + 1)
    );
    let read = read_theme_css(&deep, &[]);
    assert!(read.root.is_empty());
    assert!(read.issues.contains(&CssIssue::NestingTooDeep));
    let huge = format!(":root {{ --a: {} }}", "x".repeat(5 * 1024 * 1024));
    assert!(matches!(
        read_theme_css(&huge, &[]).issues.first(),
        Some(CssIssue::TooLarge { .. })
    ));
}

#[test]
fn app_theme_variables_define_utilities() {
    let system = from_css(&["@theme { --color-brand: #0f766e; --spacing-gutter: 6mm; }"]);
    assert_eq!(background(&system, "bg-brand"), "#0f766e");
    assert_eq!(background(&system, "bg-brand/50"), "#0f766e80");
    let Some(gutter) = style(&system, "p-gutter").padding.left else {
        panic!("p-gutter");
    };
    assert!((gutter.pt - 6.0 * 72.0 / 25.4).abs() < 1e-3);
    // Tailwind's defaults stay.
    assert_eq!(background(&system, "bg-white"), "#ffffff");
}

#[test]
fn the_override_order_follows_the_browser() {
    let css = "
        @theme { --color-brand: #000001; --color-only-theme: #000002; }
        :root { --color-brand: #000003; --rentner-surface: #181a1f; }
        .rentner-pdf { --rentner-surface: #fefefe; }
        :root { --color-late: #000004; }
    ";
    let (system, issues) = themed(&ThemeOptions {
        stylesheets: vec![ThemeStylesheet::new(css)],
        variables: vec![("--color-only-theme".into(), "#000005".into())],
        ..ThemeOptions::default()
    });
    assert!(issues.is_empty(), "{issues:?}");
    // `:root` beats `@theme` (unlayered beats `@layer theme`).
    assert_eq!(background(&system, "bg-brand"), "#000003");
    // Scope beats `:root` beats the paper value.
    assert_eq!(background(&system, "bg-(--rentner-surface)"), "#fefefe");
    // JS overrides beat everything.
    assert_eq!(background(&system, "bg-only-theme"), "#000005");
    // `:root` tokens never define utilities.
    assert_eq!(issue(&system, "bg-late").code, WarningCode::InvalidValue);
}

#[test]
fn scopes_are_configurable() {
    let css = ":root { --rentner-surface: #222222 } .pdf-theme { --rentner-surface: #fafafa }";
    let custom = ThemeStylesheet::new(css).with_scopes([".pdf-theme"]);
    let (system, issues) = themed(&ThemeOptions {
        stylesheets: vec![custom],
        ..ThemeOptions::default()
    });
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(background(&system, "bg-(--rentner-surface)"), "#fafafa");
    // The default scope does not apply when others are named.
    let without = ThemeStylesheet::new(css).with_scopes(Vec::<String>::new());
    let (system, _) = themed(&ThemeOptions {
        stylesheets: vec![without],
        ..ThemeOptions::default()
    });
    assert_eq!(background(&system, "bg-(--rentner-surface)"), "#222222");
}

#[test]
fn default_declarations_never_replace_app_values() {
    let system = from_css(&[
        "@theme { --color-brand: #111111; }",
        "@theme default { --color-brand: #222222; --color-fallback: #333333; }",
    ]);
    assert_eq!(background(&system, "bg-brand"), "#111111");
    assert_eq!(background(&system, "bg-fallback"), "#333333");
    // App values replace Tailwind's `@theme default` palette.
    let system = from_css(&["@theme { --color-red-500: #ff0000; }"]);
    assert_eq!(background(&system, "bg-red-500"), "#ff0000");
}

#[test]
fn resets_remove_namespaces_like_tailwind() {
    let system = from_css(&["@theme { --color-*: initial; --color-brand: #0f766e; }"]);
    assert_eq!(issue(&system, "bg-red-500").code, WarningCode::InvalidValue);
    assert_eq!(background(&system, "bg-brand"), "#0f766e");
    // `--text-*` keeps `--text-shadow-*`; `--font-*` keeps weights.
    let system = from_css(&["@theme { --font-*: initial; --text-*: initial; }"]);
    assert_eq!(system.theme().font_weight("bold"), Some(700));
    assert!(system.theme().font_family("sans").is_none());
    assert!(system.theme().text("sm").is_none());
    assert!(system.theme().var("--text-shadow-sm").is_some());
    // `--*: initial` clears every theme variable, also `tailwind.css`'s.
    let system = from_css(&["@theme { --*: initial; --spacing: 2mm; }"]);
    assert!(system.theme().color("paper").is_none());
    let Some(padding) = style(&system, "p-2").padding.top else {
        panic!("p-2");
    };
    assert!((padding.pt - 4.0 * 72.0 / 25.4).abs() < 1e-3);
    // Paper tokens are no theme variables; they stay.
    assert_eq!(background(&system, "bg-(--rentner-surface)"), "#ffffff");
}

#[test]
fn js_overrides_follow_theme_rules() {
    let (system, issues) = themed(&ThemeOptions {
        variables: vec![
            ("--color-*".into(), "initial".into()),
            ("--color-brand".into(), " #0f766e ".into()),
            ("--rentner-surface".into(), "initial".into()),
            ("color".into(), "red".into()),
            ("--text-*".into(), "red".into()),
        ],
        ..ThemeOptions::default()
    });
    let options = ThemeOptions::default();
    let messages: Vec<String> = issues
        .iter()
        .map(|issue| {
            let warning = issue.warning(&options);
            format!("{} {}", warning.path().unwrap_or("-"), warning.message())
        })
        .collect();
    assert_eq!(
        messages,
        [
            "theme.variables `color` is ignored: theme variables are custom properties such as `--color-brand`",
            "theme.variables `--text-*` resets a namespace and only accepts `initial`",
        ]
    );
    // The rejected reset leaves the text sizes alone.
    assert!(system.theme().text("sm").is_some());
    assert_eq!(background(&system, "bg-brand"), "#0f766e");
    assert_eq!(issue(&system, "bg-white").code, WarningCode::InvalidValue);
    assert!(system.theme().var("--rentner-surface").is_none());
}

#[test]
fn print_media_and_layers_apply_on_paper() {
    let system = from_css(&["@layer base { :root { --rentner-muted: #555555 } }
         @media print { .rentner-pdf { --rentner-border: #444444 } }
         @media screen, (prefers-color-scheme: dark) { :root { --rentner-border: #000000 } }"]);
    assert_eq!(background(&system, "bg-(--rentner-muted)"), "#555555");
    assert_eq!(background(&system, "bg-(--rentner-border)"), "#444444");
}

#[test]
fn var_and_theme_fallbacks_resolve() {
    let system = from_css(&["@theme inline {
            --color-a: var(--undefined-token, #010101);
            --color-b: --theme(--color-a, #020202);
            --color-c: var(--missing, var(--also-missing, #030303));
        }"]);
    assert_eq!(background(&system, "bg-a"), "#010101");
    assert_eq!(background(&system, "bg-b"), "#010101");
    assert_eq!(background(&system, "bg-c"), "#030303");
}

#[test]
fn variable_shorthands_take_a_fallback_like_var() {
    // Tailwind v4 reads `bg-(--x,red)` as `var(--x,red)`.
    let system = system();
    assert_eq!(
        background(&system, "bg-(--color-red-500,#000)"),
        background(&system, "bg-red-500")
    );
    assert_eq!(background(&system, "bg-(--missing,#010203)"), "#010203");
    assert_eq!(
        background(&system, "bg-(color:--missing,var(--color-red-500))"),
        background(&system, "bg-red-500")
    );
    let Some(Color::Rgba(faded)) = style(&system, "bg-black/(--missing,50%)").background_color
    else {
        panic!("an sRGB color");
    };
    assert!((faded.a - 0.5).abs() < 1e-6, "{faded:?}");
    assert_eq!(
        style(&system, "text-sm/(--missing,2)").line_height,
        Some(LineHeight::Multiplier(2.0))
    );
    assert_eq!(
        issue(&system, "bg-(--missing)").code,
        WarningCode::InvalidValue
    );
}

#[test]
fn a_unitless_zero_pairs_letter_spacing_like_a_length() {
    let system = from_css(&["@theme {
            --text-title: 1.25rem;
            --text-title--letter-spacing: 0;
        }"]);
    assert_eq!(
        style(&system, "text-title").letter_spacing,
        Some(Length::ZERO)
    );
    // An explicit `tracking-*` still beats the pair.
    assert_eq!(
        style(&system, "text-title tracking-wide").letter_spacing,
        Some(Length::em(0.025))
    );
}

#[test]
fn problems_name_their_stylesheet() {
    let options = ThemeOptions {
        stylesheets: vec![
            ThemeStylesheet::new("@theme { --color-good: #123456; }"),
            ThemeStylesheet::new(
                "@theme { --color-bad: nope; --color-cycle: var(--color-cycle);
                 --color-missing: var(--nowhere); }",
            )
            .with_source("src/pdf.css")
            .with_scopes(["", ".a { x }"]),
        ],
        root_font_size: Some(f32::NAN),
        ..ThemeOptions::default()
    };
    let (system, issues) = themed(&options);
    assert_eq!(background(&system, "bg-good"), "#123456");
    let messages: Vec<String> = issues
        .iter()
        .map(|issue| {
            let warning = issue.warning(&options);
            assert_eq!(warning.code(), WarningCode::InvalidTheme);
            format!("{} {}", warning.path().unwrap_or("-"), warning.message())
        })
        .collect();
    assert_eq!(messages.len(), 6, "{messages:#?}");
    let has = |needle: &str| messages.iter().any(|message| message.contains(needle));
    assert!(has("rootFontSize the root font size"));
    assert_eq!(
        messages
            .iter()
            .filter(|message| message.starts_with("src/pdf.css "))
            .count(),
        5
    );
    assert!(has("`--color-bad: nope` is not a valid color token"));
    assert!(has("`--color-missing` uses `--nowhere`"));
    assert!(has("`--color-cycle` has a cyclic"));
    assert!(has("the scope selector `.a { x }` is ignored"));
}

#[test]
fn root_font_size_scales_rem_values() {
    let (system, issues) = themed(&ThemeOptions {
        root_font_size: Some(20.0),
        ..ThemeOptions::default()
    });
    assert!(issues.is_empty());
    // `p-4` is 1rem = 20 px = 15 pt.
    assert_eq!(style(&system, "p-4").padding.top, Some(Length::pt(15.0)));
    assert_eq!(system.theme().units().root_font_size_pt, 15.0);
}

#[test]
fn real_tailwind_projects_and_sibling_tokens() {
    let system = from_css(&[TANSTACK_DUMMY_CSS, RENTNER_TABLE_THEME_CSS]);
    assert_eq!(background(&system, "bg-primary"), "#2563eb");
    // RentnerTable's accent falls back to the app's primary color …
    assert_eq!(background(&system, "bg-rentner-accent"), "#2563eb");
    // … and its surface to the paper value instead of the dark UI default.
    assert_eq!(background(&system, "bg-rentner-surface"), "#ffffff");
    assert_eq!(
        hex(style(&system, "text-rentner-foreground").color),
        "#111827"
    );
    // An app that sets dark tokens on `:root` keeps paper colors in `.rentner-pdf`.
    let dark = ":root { --rentner-surface: #181a1f } .rentner-pdf { --rentner-surface: #ffffff }";
    let system = from_css(&[RENTNER_TABLE_THEME_CSS, dark]);
    assert_eq!(background(&system, "bg-rentner-surface"), "#ffffff");
}

#[test]
fn resolved_variable_cache_preserves_depth_and_fallbacks() {
    use crate::style::values::{VarCache, VarError, substitute_vars};
    let lookup = |name: &str| match name {
        "--a" => Some("var(--b)"),
        "--b" => Some("var(--missing, 1px)"),
        "--reset" => Some("initial"),
        _ => None,
    };
    let mut cache = VarCache::default();
    assert_eq!(
        substitute_vars("var(--a)", &lookup, 3, Some(&mut cache)).as_deref(),
        Ok("1px")
    );
    assert_eq!(
        substitute_vars("var(--a)", &lookup, 2, Some(&mut cache)),
        Err(VarError::TooDeep)
    );
    assert_eq!(
        substitute_vars("var(--reset, 2px)", &lookup, 1, Some(&mut cache)).as_deref(),
        Ok("2px")
    );
}
