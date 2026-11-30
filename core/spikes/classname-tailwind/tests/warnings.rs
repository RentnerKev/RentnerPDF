#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use common::engine;
use rentnerpdf_spike_classname_tailwind::{
    ClassWarning, Limits, StyleEngine, Theme, ThemeOptions, WarningCode,
};

fn warning(classes: &str) -> ClassWarning {
    let engine = engine();
    let resolved = engine.parse_uncached(classes);
    assert_eq!(
        resolved.warnings().len(),
        1,
        "{classes}: {:?}",
        resolved.warnings()
    );
    resolved.warnings()[0].clone()
}

#[test]
fn unknown_classes_get_suggestions() {
    for (class, suggestion) in [
        ("bg-gary-50", "bg-gray-50"),
        ("text-centre", "text-center"),
        ("pading-4", "p-4"),
        ("felx", "flex"),
        ("itmes-center", "items-center"),
        ("break-inside-avoide", "break-inside-avoid"),
        ("keep-with-nxt", "keep-with-next"),
        ("font-blod", "font-bold"),
        ("rounded-lgg", "rounded-lg"),
        ("text-brnd", "text-brand"),
    ] {
        let warning = warning(class);
        assert!(
            matches!(
                warning.code,
                WarningCode::UnknownClass | WarningCode::InvalidValue
            ),
            "{class}: {warning:?}"
        );
        assert_eq!(warning.suggestion.as_deref(), Some(suggestion), "{class}");
    }
}

#[test]
fn unsupported_utilities_explain_alternatives() {
    for (class, code) in [
        ("shadow-md", WarningCode::UnsupportedClass),
        ("space-x-4", WarningCode::UnsupportedClass),
        ("bg-linear-to-r", WarningCode::UnsupportedClass),
        ("fixed", WarningCode::UnsupportedClass),
        ("w-screen", WarningCode::UnsupportedClass),
        ("cursor-pointer", WarningCode::NoEffect),
        ("transition-colors", WarningCode::NoEffect),
        ("select-none", WarningCode::NoEffect),
        ("nth-3:p-4", WarningCode::UnsupportedVariant),
    ] {
        let warning = warning(class);
        assert_eq!(warning.code, code, "{class}: {warning:?}");
    }
    let message = warning("space-y-2").to_string();
    assert!(message.contains("gap-y-"), "{message}");
}

#[test]
fn invalid_values() {
    for class in [
        "w-[42xx]",
        "text-(--color-missing)",
        "bg-[url(x.png)]",
        "grid-cols-0",
        "widows-0",
        "opacity-150",
        "col-span-0",
        "bg-red-500/200",
        "p-[1fr]",
    ] {
        let warning = warning(class);
        assert!(
            matches!(
                warning.code,
                WarningCode::InvalidValue | WarningCode::UnsupportedClass
            ),
            "{class}: {warning:?}"
        );
    }
}

#[test]
fn malformed_tokens_never_panic() {
    for class in [
        "[", "]", "p-[", "bg-(--x", ":", "::p-4", "!", "-", "!-", "[:]", "p-4/", "w-1/0",
    ] {
        let engine = engine();
        let resolved = engine.parse_uncached(class);
        assert!(!resolved.warnings().is_empty(), "{class}");
    }
}

#[test]
fn limits_truncate_with_warning() {
    let limits = Limits {
        max_classes: 3,
        max_class_list_bytes: 64,
        max_variants: 2,
        ..Limits::default()
    };
    let engine = StyleEngine::new(Theme::rentnerpdf_default(ThemeOptions {
        limits,
        ..ThemeOptions::default()
    }));
    let resolved = engine.parse_uncached("p-1 p-2 p-3 p-4 p-5");
    assert_eq!(resolved.warnings()[0].code, WarningCode::LimitExceeded);
    let long = "p-4 ".repeat(40);
    let resolved = engine.parse_uncached(&long);
    assert!(
        resolved
            .warnings()
            .iter()
            .any(|warning| warning.code == WarningCode::LimitExceeded)
    );
    let resolved = engine.parse_uncached("odd:print:first:p-4");
    assert_eq!(resolved.warnings()[0].code, WarningCode::LimitExceeded);
    let huge = format!("w-[{}]", "1".repeat(10_000));
    let resolved = engine.parse_uncached(&huge);
    assert_eq!(resolved.warnings()[0].code, WarningCode::LimitExceeded);
}
