//! Class problems: codes, "did you mean" suggestions and advice.

use super::{app_system, issue, issues, style, system};
use crate::warning::WarningCode;

#[test]
fn unknown_classes_get_suggestions() {
    let system = app_system();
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
        let issue = issue(&system, class);
        assert!(
            matches!(
                issue.code,
                WarningCode::UnknownClass | WarningCode::InvalidValue
            ),
            "{class}: {issue:?}"
        );
        assert_eq!(issue.suggestion.as_deref(), Some(suggestion), "{class}");
        assert_eq!(issue.class.as_ref(), class);
    }
}

#[test]
fn unsupported_utilities_explain_alternatives() {
    let system = system();
    for (class, code) in [
        ("drop-shadow-md", WarningCode::UnsupportedClass),
        ("place-content-baseline", WarningCode::UnsupportedClass),
        ("bg-origin-border", WarningCode::UnsupportedClass),
        ("fixed", WarningCode::UnsupportedClass),
        ("w-screen", WarningCode::UnsupportedClass),
        ("nth-3:p-4", WarningCode::UnsupportedClass),
        ("[&>p]:p-4", WarningCode::UnsupportedClass),
        ("[color:red]", WarningCode::UnsupportedClass),
        ("cursor-pointer", WarningCode::NoEffect),
        ("transition-colors", WarningCode::NoEffect),
        ("select-none", WarningCode::NoEffect),
    ] {
        assert_eq!(issue(&system, class).code, code, "{class}");
    }
    assert!(issue(&system, "sticky").message.contains("repeat-header"));
}

#[test]
fn screen_responsive_and_interactive_variants_warn_as_ignored() {
    let system = system();
    for class in [
        "hover:p-8",
        "focus:p-8",
        "dark:bg-black",
        "sm:flex-row",
        "2xl:p-1",
        "max-md:p-1",
        "@md:p-1",
        "group-hover:underline",
        "peer-checked:p-1",
        "aria-selected:p-1",
        "data-active:p-1",
        "before:p-1",
    ] {
        assert_eq!(
            issue(&system, class).code,
            WarningCode::IgnoredVariant,
            "{class}"
        );
    }
    assert_eq!(issue(&system, "fancy:p-1").code, WarningCode::UnknownClass);
}

#[test]
fn invalid_values() {
    let system = system();
    for class in [
        "w-[42xx]",
        "text-(--color-missing)",
        "grid-cols-0",
        "grid-cols-1001",
        "widows-0",
        "opacity-150",
        "col-span-0",
        "bg-red-500/200",
        "-p-4",
        "[orphans:many]",
    ] {
        let issue = issue(&system, class);
        assert_eq!(issue.code, WarningCode::InvalidValue, "{class}: {issue:?}");
    }
    assert_eq!(
        issue(&system, "bg-[url(x.png)]").code,
        WarningCode::UnsupportedClass
    );
}

#[test]
fn negating_the_smallest_integer_is_an_invalid_value() {
    let system = system();
    for class in [
        "-order-[-2147483648]",
        "-col-start-[-2147483648]",
        "-row-end-[-2147483648]",
    ] {
        assert_eq!(
            issue(&system, class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
    assert_eq!(style(&system, "-order-[-2147483647]").order, Some(i32::MAX));
}

#[test]
fn bare_numbers_must_be_spelled_like_tailwind_prints_them() {
    // Tailwind v4 takes a bare value only if `String(Number(value))` gives
    // it back: no sign, exponent, leading `.` or redundant zeros.
    let system = system();
    for class in [
        "p-1e2",
        "p-.5",
        "p-01",
        "p-1.50",
        "p-+2",
        "p-2e38",
        "p-200000000000000000000000000000000000000",
        "leading-1e1",
        "text-sm/06",
        "border-+2",
        "order-+3",
        "col-span-+2",
        "col-start-01",
        "grid-cols-+2",
        "w-+1/2",
        "w-1/02",
        "bg-red-500/+50",
        "bg-red-500/.5",
        "bg-red-500/5e1",
        "opacity-+50",
        "grow-+2",
        "widows-02",
    ] {
        assert_eq!(
            issue(&system, class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
    // Canonical spellings and arbitrary CSS values still apply.
    for class in [
        "p-0.5",
        "p-10",
        "border-2",
        "order-3",
        "order-[+3]",
        "grid-cols-12",
        "w-1/2",
        "bg-red-500/12.5",
        "opacity-0",
        "grow-[1.5]",
        "widows-2",
        "grid-cols-[repeat(+2,1fr)]",
    ] {
        assert!(issues(&system, class).is_empty(), "{class}");
    }
}

#[test]
fn max_sizes_reject_auto_like_typed_styles() {
    // `max-width: auto` is invalid CSS and Tailwind has no `max-w-auto`.
    let system = system();
    for class in ["max-w-auto", "max-h-auto", "max-w-[auto]", "max-h-[auto]"] {
        assert_eq!(
            issue(&system, class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
    for class in ["w-auto", "h-[auto]", "min-w-auto", "max-w-none"] {
        assert!(issues(&system, class).is_empty(), "{class}");
    }
}

#[test]
fn arbitrary_colors_explain_why_they_fail() {
    let system = system();
    for (class, code, message) in [
        (
            "bg-[color(display-p3_1_0_0)]",
            WarningCode::UnsupportedClass,
            "color() is not supported in PDF colors",
        ),
        (
            "bg-[lab(50%_40_30)]",
            WarningCode::UnsupportedClass,
            "lab() is not supported in PDF colors",
        ),
        (
            "text-[lab(50%_40_30)]",
            WarningCode::UnsupportedClass,
            "lab() is not supported in PDF colors",
        ),
        (
            "border-[hwb(0_0%_0%)]",
            WarningCode::UnsupportedClass,
            "hwb() is not supported in PDF colors",
        ),
        (
            "bg-[color:lab(50%_40_30)]",
            WarningCode::UnsupportedClass,
            "lab() is not supported in PDF colors",
        ),
        (
            "bg-[#12345]",
            WarningCode::InvalidValue,
            "`#12345` is not a color",
        ),
        (
            "text-[#12345]",
            WarningCode::InvalidValue,
            "`#12345` is not a color",
        ),
        (
            "bg-[url(x.png)]",
            WarningCode::UnsupportedClass,
            "a class cannot load an image; pass it as the `background` of the View, Page, Row or Cell, or use bg-linear-*, bg-radial-* or bg-conic-* for gradients",
        ),
        (
            "bg-[linear-gradient(red,blue)]",
            WarningCode::UnsupportedClass,
            "a class cannot load an image; pass it as the `background` of the View, Page, Row or Cell, or use bg-linear-*, bg-radial-* or bg-conic-* for gradients",
        ),
    ] {
        let issue = issue(&system, class);
        assert_eq!(
            (issue.code, issue.message.as_str()),
            (code, message),
            "{class}"
        );
    }
}

#[test]
fn arbitrary_border_widths_reject_a_modifier_like_bare_ones() {
    let system = system();
    for class in [
        "border-2/50",
        "border-[3px]/50",
        "border-(length:--spacing)/50",
    ] {
        assert_eq!(
            issue(&system, class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
    for class in ["border-[3px]", "border-red-500/50", "border-[#f00]/50"] {
        assert!(issues(&system, class).is_empty(), "{class}");
    }
}

#[test]
fn empty_font_families_are_invalid_like_typed_ones() {
    let system = system();
    for class in ["font-[]", "font-[_]", "font-['']", "font-[,]"] {
        assert_eq!(
            issue(&system, class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
    assert!(issues(&system, "font-['Inter']").is_empty());
    // Nor does an empty `--font-*` token.
    let (theme, problems) = crate::style::theme::Theme::from_sources(
        crate::style::units::UnitContext::default(),
        &["@theme { --font-empty: ; }"],
    );
    assert!(problems.is_empty(), "{problems:?}");
    let themed = crate::style::StyleSystem::with_theme(std::sync::Arc::new(theme));
    for class in ["font-empty", "font-(--font-empty)"] {
        assert_eq!(
            issue(&themed, class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
}

#[test]
fn malformed_and_oversized_tokens_never_panic() {
    let system = system();
    for class in [
        "[", "]", "p-[", "bg-(--x", ":", "::p-4", "!", "-", "!-", "[:]", "p-4/", "w-1/0",
    ] {
        assert!(!issues(&system, class).is_empty(), "{class}");
    }
    let long = format!("w-[{}]", "1".repeat(600));
    let issue = issue(&system, &long);
    assert_eq!(issue.code, WarningCode::InvalidValue);
    assert!(
        issue.class.len() < 100,
        "the class is shortened in the warning"
    );
    assert_eq!(
        self::issue(&system, "odd:even:first:last:only:print:ltr:rtl:odd:p-4").code,
        WarningCode::UnknownClass
    );
}

#[test]
fn warnings_keep_class_order_and_valid_classes_still_apply() {
    let system = system();
    let list = system.class_list("pading-4 p-4 hover:p-8 cursor-pointer");
    let codes: Vec<WarningCode> = list.issues().iter().map(|issue| issue.code).collect();
    assert_eq!(
        codes,
        [
            WarningCode::UnknownClass,
            WarningCode::IgnoredVariant,
            WarningCode::NoEffect
        ]
    );
    let style = list.compute(&crate::style::variant::NodeContext::default(), &[]);
    assert_eq!(
        style.padding.top,
        Some(crate::style::units::Length::pt(12.0))
    );
}

#[test]
fn strict_mode_covers_class_and_value_errors_only() {
    for code in [
        WarningCode::UnknownClass,
        WarningCode::InvalidValue,
        WarningCode::UnsupportedClass,
    ] {
        assert!(code.is_strict_error(), "{code}");
    }
    for code in [WarningCode::IgnoredVariant, WarningCode::NoEffect] {
        assert!(!code.is_strict_error(), "{code}");
    }
}
