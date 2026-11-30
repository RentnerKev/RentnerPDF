#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use std::sync::Arc;

use common::{engine, hex, row, shared, style};
use rentnerpdf_spike_classname_tailwind::{
    Direction, Display, Length, LengthOrAuto, LineHeight, NodeContext, WarningCode,
};

#[test]
fn last_class_wins_per_property() {
    let engine = engine();
    assert_eq!(
        style(&engine, "p-2 p-4").padding.top,
        Some(Length::pt(12.0))
    );
    assert_eq!(style(&engine, "p-4 p-2").padding.top, Some(Length::pt(6.0)));
    assert_eq!(
        hex(style(&engine, "bg-red-500 bg-brand").background_color),
        "#0f766e"
    );
}

#[test]
fn shorthands_expand_to_longhands() {
    let engine = engine();
    let style = style(&engine, "px-2 p-4");
    assert_eq!(style.padding.left, Some(Length::pt(12.0)));
    let style = common::style(&engine, "p-4 px-2");
    assert_eq!(style.padding.left, Some(Length::pt(6.0)));
    assert_eq!(style.padding.top, Some(Length::pt(12.0)));
    // Tailwind v4: `leading-*` beats the paired line height of `text-*` in
    // any order (`var(--tw-leading, var(--text-sm--line-height))`).
    for classes in ["leading-6 text-sm", "text-sm leading-6"] {
        let style = common::style(&engine, classes);
        assert_eq!(
            style.line_height,
            Some(LineHeight::Length(Length::pt(18.0))),
            "{classes}"
        );
    }
    // A modifier sets line-height directly, so order matters again.
    let style = common::style(&engine, "leading-6 text-sm/7");
    assert_eq!(
        style.line_height,
        Some(LineHeight::Length(Length::pt(21.0)))
    );
}

#[test]
fn important_beats_order_in_both_syntaxes() {
    let engine = engine();
    assert_eq!(
        style(&engine, "p-4! p-2").padding.top,
        Some(Length::pt(12.0))
    );
    assert_eq!(
        style(&engine, "!p-4 p-2").padding.top,
        Some(Length::pt(12.0))
    );
    assert_eq!(
        style(&engine, "p-4! p-2!").padding.top,
        Some(Length::pt(6.0))
    );
}

#[test]
fn sibling_variants() {
    let engine = engine();
    let classes = "bg-white odd:bg-gray-50 first:font-bold last:border-b-0 border-b";
    let resolved = engine.parse(classes);
    assert!(resolved.is_contextual());
    let first = resolved.compute(&row(0, 3));
    let second = resolved.compute(&row(1, 3));
    let last = resolved.compute(&row(2, 3));
    assert_ne!(hex(first.background_color), "#ffffff");
    assert_eq!(hex(second.background_color), "#ffffff");
    assert_eq!(first.font_weight, Some(700));
    assert_eq!(second.font_weight, None);
    assert_eq!(last.border_width.bottom, Some(Length::ZERO));
    assert_eq!(second.border_width.bottom, Some(Length::pt(0.75)));
    // No sibling context: only unconditional rules apply.
    assert_eq!(
        hex(resolved.compute(&NodeContext::default()).background_color),
        "#ffffff"
    );
}

#[test]
fn variant_rules_beat_base_rules_regardless_of_order() {
    let engine = engine();
    // In the browser `odd:` rules come after base rules in the generated CSS.
    let early = engine.parse("odd:bg-gray-50 bg-white").compute(&row(0, 2));
    let late = engine.parse("bg-white odd:bg-gray-50").compute(&row(0, 2));
    assert_eq!(early, late);
    // Tailwind's variant order: `odd` sorts after `first`.
    let a = engine
        .parse("odd:bg-red-50 first:bg-blue-50")
        .compute(&row(0, 2));
    let b = engine
        .parse("first:bg-blue-50 odd:bg-red-50")
        .compute(&row(0, 2));
    assert_eq!(a, b);
    assert_eq!(
        a.background_color,
        style(&engine, "bg-red-50").background_color
    );
}

#[test]
fn print_variant_is_always_active() {
    let engine = engine();
    assert_eq!(
        style(&engine, "print:p-2 p-4").padding.top,
        Some(Length::pt(6.0))
    );
    assert_eq!(style(&engine, "print:hidden").display, Some(Display::None));
}

#[test]
fn direction_variants_and_logical_sides() {
    let engine = engine();
    let resolved = engine.parse("ps-4 pe-2 rtl:text-right ltr:text-left ms-auto");
    let ltr = resolved.compute(&NodeContext::new(0, 1, Direction::Ltr));
    let rtl = resolved.compute(&NodeContext::new(0, 1, Direction::Rtl));
    assert_eq!(ltr.padding.left, Some(Length::pt(12.0)));
    assert_eq!(rtl.padding.right, Some(Length::pt(12.0)));
    assert_eq!(rtl.padding.left, Some(Length::pt(6.0)));
    assert_eq!(ltr.margin.left, Some(LengthOrAuto::Auto));
    assert_eq!(rtl.margin.right, Some(LengthOrAuto::Auto));
    assert_ne!(ltr.text_align, rtl.text_align);
}

#[test]
fn screen_variants_are_ignored_with_warning() {
    let engine = engine();
    let resolved =
        engine.parse_uncached("p-4 hover:p-8 dark:bg-black sm:flex-row group-hover:underline");
    let codes: Vec<_> = resolved
        .warnings()
        .iter()
        .map(|warning| warning.code)
        .collect();
    assert_eq!(codes, vec![WarningCode::IgnoredVariant; 4]);
    let style = resolved.compute(&NodeContext::default());
    assert_eq!(style.padding.top, Some(Length::pt(12.0)));
    assert_eq!(style.background_color, None);
}

#[test]
fn resolved_styles_are_shared() {
    let engine = engine();
    let classes = "px-2 py-1 text-sm odd:bg-gray-50 border-b border-gray-200";
    let first = shared(&engine, classes, row(0, 10_000));
    let third = shared(&engine, classes, row(2, 10_000));
    let second = shared(&engine, classes, row(1, 10_000));
    assert!(Arc::ptr_eq(&first, &third));
    assert!(!Arc::ptr_eq(&first, &second));
    assert_eq!(engine.cached_class_lists(), 1);
    let plain = shared(&engine, "p-4", row(0, 2));
    let other = shared(&engine, "p-4", row(1, 2));
    assert!(Arc::ptr_eq(&plain, &other));
}

#[test]
fn cached_and_uncached_results_agree() {
    let engine = engine();
    for classes in [
        "flex gap-4 p-4 text-brand",
        "odd:bg-gray-50 even:bg-white px-2 last:border-b-0 border-b",
        "ps-4 rtl:text-right font-bold",
    ] {
        for context in [
            row(0, 3),
            row(1, 3),
            row(2, 3),
            NodeContext::new(1, 3, Direction::Rtl),
        ] {
            let uncached = engine.parse_uncached(classes).compute(&context);
            let token_cached = engine.parse_token_cached(classes).compute(&context);
            let cached = engine.parse(classes).resolve(&context);
            assert_eq!(uncached, token_cached);
            assert_eq!(uncached, *cached);
        }
    }
}
