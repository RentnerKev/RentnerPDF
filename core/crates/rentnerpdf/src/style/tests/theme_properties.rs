//! Property tests for the `@theme` reader and the theme layers (07 –
//! Security): arbitrary input never panics and stays within the limits,
//! well-formed declarations are read exactly, and the layers resolve in the
//! documented override order. `PROPTEST_CASES` raises the case count.

use proptest::prelude::*;
use proptest::test_runner::Config;

use crate::style::theme::css::{MAX_DECLARATIONS, ThemeOp, is_custom_property, read_theme_css};
use crate::style::theme::{Theme, ThemeOptions, ThemeStylesheet};

fn config() -> Config {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|cases| cases.parse().ok())
        .unwrap_or(256);
    Config {
        cases,
        ..Config::default()
    }
}

/// CSS-like token soup: every construct the reader distinguishes.
fn css_soup() -> impl Strategy<Value = String> {
    let fragment = prop_oneof![
        Just("@theme"),
        Just("@theme default inline reference"),
        Just("@layer base"),
        Just("@media print"),
        Just("@media screen"),
        Just("@import 'x.css';"),
        Just("@keyframes k"),
        Just(":root"),
        Just("html"),
        Just(".rentner-pdf"),
        Just(".other"),
        Just("{"),
        Just("}"),
        Just(";"),
        Just(":"),
        Just(","),
        Just("--color-a"),
        Just("--color-*"),
        Just("--*"),
        Just("--spacing"),
        Just("--text-a--line-height"),
        Just("initial"),
        Just("var(--color-a"),
        Just("--theme(--color-a, #fff)"),
        Just(")"),
        Just("("),
        Just("["),
        Just("]"),
        Just("/*"),
        Just("*/"),
        Just("'"),
        Just("\""),
        Just("\\"),
        Just("!important"),
        Just("oklch(50% 0.1 10)"),
        Just("#0f766e"),
        Just("1rem"),
        Just(" "),
        Just("\n"),
        Just("ä"),
        Just("😀"),
        Just("\u{0}"),
    ];
    prop::collection::vec(fragment, 0..80).prop_map(|parts| parts.concat())
}

/// A custom property name such as `--color-a1`.
fn name() -> impl Strategy<Value = String> {
    "--(color|spacing|text|radius|x)-[a-z][a-z0-9]{0,6}"
}

/// A value without characters that end a declaration.
fn value() -> impl Strategy<Value = String> {
    "[a-z0-9#%. ]{1,12}"
        .prop_map(|value| value.trim().to_owned())
        .prop_filter("non-empty and not a reset", |value| {
            !value.is_empty() && !value.eq_ignore_ascii_case("initial")
        })
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn arbitrary_text_never_panics(css in any::<String>()) {
        let read = read_theme_css(&css, &[".rentner-pdf"]);
        prop_assert!(read.theme.len() + read.root.len() + read.scope.len() <= MAX_DECLARATIONS);
        for (name, _) in read.root.iter().chain(&read.scope) {
            prop_assert!(is_custom_property(name), "{name}");
        }
    }

    #[test]
    fn css_soup_never_panics_and_builds_a_theme(css in css_soup(), variable in css_soup()) {
        let read = read_theme_css(&css, &[".rentner-pdf"]);
        for op in &read.theme {
            if let ThemeOp::Set { name, .. } | ThemeOp::Remove { name, .. } = op {
                prop_assert!(is_custom_property(name), "{name}");
            }
        }
        let options = ThemeOptions {
            stylesheets: vec![ThemeStylesheet::new(css)],
            variables: vec![("--color-a".into(), variable)],
            ..ThemeOptions::default()
        };
        let (_, issues) = Theme::from_options(&options);
        for issue in &issues {
            let warning = issue.warning(&options);
            prop_assert!(warning.path().is_some());
        }
    }

    #[test]
    fn well_formed_declarations_are_read_exactly(
        theme in prop::collection::vec((name(), value()), 0..12),
        root in prop::collection::vec((name(), value()), 0..12),
        scope in prop::collection::vec((name(), value()), 0..12),
    ) {
        let block = |entries: &[(String, String)]| {
            entries.iter().map(|(name, value)| format!("  {name}: {value};\n")).collect::<String>()
        };
        let css = format!(
            "/* app */\n@theme {{\n{}}}\n:root {{\n{}}}\n.rentner-pdf {{\n{}}}\n",
            block(&theme),
            block(&root),
            block(&scope),
        );
        let read = read_theme_css(&css, &[".rentner-pdf"]);
        prop_assert!(read.issues.is_empty(), "{:?}", read.issues);
        let expected: Vec<ThemeOp> = theme
            .iter()
            .map(|(name, value)| ThemeOp::Set { name: name.clone(), value: value.clone(), default: false })
            .collect();
        prop_assert_eq!(read.theme, expected);
        prop_assert_eq!(read.root, root);
        prop_assert_eq!(read.scope, scope);
    }

    #[test]
    fn layers_resolve_in_the_documented_order(
        layers in prop::collection::vec(any::<bool>(), 4),
    ) {
        // `--x-token` in each layer present: @theme, :root, scope, JS.
        let mut css = String::new();
        let candidates = [
            ("@theme", "theme"),
            (":root", "root"),
            (".rentner-pdf", "scope"),
        ];
        for ((selector, value), present) in candidates.iter().zip(&layers) {
            if *present {
                css.push_str(&format!("{selector} {{ --x-token: {value}; }}\n"));
            }
        }
        let variables = if layers.get(3).copied().unwrap_or(false) {
            vec![("--x-token".to_owned(), "js".to_owned())]
        } else {
            Vec::new()
        };
        let options = ThemeOptions {
            stylesheets: vec![ThemeStylesheet::new(css)],
            variables,
            ..ThemeOptions::default()
        };
        let (theme, issues) = Theme::from_options(&options);
        prop_assert!(issues.is_empty(), "{issues:?}");
        let expected = ["theme", "root", "scope", "js"]
            .iter()
            .zip(&layers)
            .filter(|(_, present)| **present)
            .map(|(value, _)| *value)
            .next_back();
        prop_assert_eq!(theme.var("--x-token"), expected);
    }
}
