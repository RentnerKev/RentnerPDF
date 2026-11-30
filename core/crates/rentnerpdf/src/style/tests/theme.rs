//! The built-in theme: Tailwind's `theme.css`, RentnerPDF's tokens and the
//! paper values, read by the minimal `@theme` reader.

use super::{hex, issue, style, system};
use crate::style::decl::{LineHeight, Size};
use crate::style::theme::Theme;
use crate::style::theme::css::{CssIssue, read_theme_css};
use crate::style::units::{Length, UnitContext};
use crate::warning::WarningCode;

#[test]
fn embedded_theme_files_read_without_problems() {
    let (theme, problems) = Theme::from_sources(UnitContext::default(), &[]);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(theme.spacing(), Some(Length::pt(3.0)));
    assert_eq!(theme.font_weight("semibold"), Some(600));
    assert_eq!(theme.default_radius(), Some(Length::pt(3.0)));
    let Some(families) = theme.font_family("sans") else {
        panic!("--font-sans");
    };
    assert_eq!(families.first().map(AsRef::as_ref), Some("-apple-system"));
    // `--theme(--font-sans--font-feature-settings, initial)` falls back.
    assert_eq!(
        theme.var("--default-font-feature-settings"),
        Some("initial")
    );
}

#[test]
fn the_tailwind_theme_is_embedded_unchanged() {
    let css = include_str!("../../../assets/theme/tailwind-theme.css");
    assert!(css.starts_with("@theme default {\n  --font-sans:"));
    assert!(css.contains("@theme default inline reference {"));
    let read = read_theme_css(css);
    assert!(read.issues.is_empty());
    assert!(
        read.tokens.is_empty(),
        "Tailwind's theme has no :root tokens"
    );
}

#[test]
fn rentnerpdf_tokens_are_additive() {
    let system = system();
    // `--spacing-page: 20mm` gives `p-page`.
    let Some(page) = style(&system, "p-page").padding.top else {
        panic!("p-page");
    };
    assert!((page.pt - 20.0 * 72.0 / 25.4).abs() < 1e-3);
    assert_eq!(hex(style(&system, "bg-paper").background_color), "#ffffff");
    assert_eq!(hex(style(&system, "text-ink").color), "#111827");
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
        assert_eq!(
            hex(style(&system, &format!("bg-({token})")).background_color),
            expected,
            "{token}"
        );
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
fn the_reader_skips_everything_but_theme_and_root_properties() {
    let read = read_theme_css(
        "/* c */ @import 'x'; .a { --no: 1 } :root, html { --yes: 2; color: red }
         @theme { --t: 3; color: red; @keyframes k { to { opacity: 1 } } }
         @utility u { break-after: avoid; } @media print { :root { --print: 4 } }",
    );
    assert_eq!(read.tokens, [("--yes".to_owned(), "2".to_owned())]);
    assert_eq!(read.theme, [("--t".to_owned(), "3".to_owned())]);
    assert_eq!(
        read.issues,
        [CssIssue::IgnoredDeclaration {
            name: "color".into()
        }]
    );
    let broken = read_theme_css("@theme { --a: 1; /* open");
    assert!(broken.issues.contains(&CssIssue::UnterminatedComment));
}
