//! The documented cascade (D-08 in 05-api.md).

use std::sync::Arc;

use super::{app_system, hex, row, style, system};
use crate::ir::{Document, OverflowWrap, WordBreak};
use crate::style::decl::{Decl, Direction, Display, LengthOrAuto, LineHeight};
use crate::style::units::Length;
use crate::style::variant::NodeContext;
use crate::text::{TextWrapMode, WhiteSpaceCollapse};

#[test]
fn last_class_wins_per_property() {
    let system = app_system();
    assert_eq!(
        style(&system, "p-2 p-4").padding.top,
        Some(Length::pt(12.0))
    );
    assert_eq!(style(&system, "p-4 p-2").padding.top, Some(Length::pt(6.0)));
    assert_eq!(
        hex(style(&system, "bg-red-500 bg-brand").background_color),
        "#0f766e"
    );
}

#[test]
fn shorthands_expand_to_longhands() {
    let system = system();
    let style_of = |classes| style(&system, classes);
    assert_eq!(style_of("px-2 p-4").padding.left, Some(Length::pt(12.0)));
    let mixed = style_of("p-4 px-2");
    assert_eq!(mixed.padding.left, Some(Length::pt(6.0)));
    assert_eq!(mixed.padding.top, Some(Length::pt(12.0)));
}

#[test]
fn explicit_leading_beats_the_paired_line_height_in_any_order() {
    // Tailwind v4: `line-height: var(--tw-leading, var(--text-sm--line-height))`.
    let system = system();
    for classes in ["leading-6 text-sm", "text-sm leading-6"] {
        assert_eq!(
            style(&system, classes).line_height,
            Some(LineHeight::Length(Length::pt(18.0))),
            "{classes}"
        );
    }
    // A `/` modifier sets the line height directly, so order matters again.
    assert_eq!(
        style(&system, "leading-6 text-sm/7").line_height,
        Some(LineHeight::Length(Length::pt(21.0)))
    );
    // Every later font size replaces the pair of an earlier one.
    let later = style(&system, "text-sm/6 text-base");
    assert_eq!(later.line_height, Some(LineHeight::Multiplier(1.5)));
    assert_eq!(later.font_size, Some(Length::pt(12.0)));
}

#[test]
fn important_classes_come_after_normal_ones_in_both_syntaxes() {
    let system = system();
    let top = |classes| style(&system, classes).padding.top;
    assert_eq!(top("p-4! p-2"), Some(Length::pt(12.0)));
    assert_eq!(top("!p-4 p-2"), Some(Length::pt(12.0)));
    assert_eq!(top("p-4! p-2!"), Some(Length::pt(6.0)));
}

#[test]
fn sibling_variants_match_by_position() {
    let system = system();
    let list =
        system.class_list("bg-white odd:bg-gray-50 first:font-bold last:border-b-0 border-b");
    assert!(list.is_contextual());
    let first = list.compute(&row(0, 3), &[]);
    let second = list.compute(&row(1, 3), &[]);
    let last = list.compute(&row(2, 3), &[]);
    assert_ne!(hex(first.background_color), "#ffffff");
    assert_eq!(hex(second.background_color), "#ffffff");
    assert_eq!(first.font_weight, Some(700));
    assert_eq!(second.font_weight, None);
    assert_eq!(last.border_width.bottom, Some(Length::ZERO));
    assert_eq!(second.border_width.bottom, Some(Length::pt(0.75)));
    // Without sibling context only unconditional rules apply.
    let alone = list.compute(&NodeContext::default(), &[]);
    assert_eq!(hex(alone.background_color), "#ffffff");
    let only = system.class_list("only:italic").compute(&row(0, 1), &[]);
    assert!(only.font_style.is_some());
}

#[test]
fn variant_rules_follow_base_rules_in_tailwinds_variant_order() {
    let system = system();
    let compute = |classes: &str| system.class_list(classes).compute(&row(0, 2), &[]);
    // Variant rules come after base rules in the CSS Tailwind generates.
    assert_eq!(
        compute("odd:bg-gray-50 bg-white"),
        compute("bg-white odd:bg-gray-50")
    );
    // `odd` sorts after `first` in Tailwind's variant order.
    let a = compute("odd:bg-red-50 first:bg-blue-50");
    assert_eq!(a, compute("first:bg-blue-50 odd:bg-red-50"));
    assert_eq!(
        a.background_color,
        style(&system, "bg-red-50").background_color
    );
}

#[test]
fn print_variant_is_always_active_and_sorts_late() {
    let system = system();
    assert_eq!(
        style(&system, "print:p-2 p-4").padding.top,
        Some(Length::pt(6.0))
    );
    assert_eq!(style(&system, "print:hidden").display, Some(Display::None));
}

#[test]
fn direction_variants_and_logical_sides() {
    let system = system();
    let list = system.class_list("ps-4 pe-2 rtl:text-right ltr:text-left ms-auto");
    let ltr = list.compute(&NodeContext::new(0, 1, Direction::Ltr), &[]);
    let rtl = list.compute(&NodeContext::new(0, 1, Direction::Rtl), &[]);
    assert_eq!(ltr.padding.left, Some(Length::pt(12.0)));
    assert_eq!(rtl.padding.right, Some(Length::pt(12.0)));
    assert_eq!(rtl.padding.left, Some(Length::pt(6.0)));
    assert_eq!(ltr.margin.left, Some(LengthOrAuto::Auto));
    assert_eq!(rtl.margin.right, Some(LengthOrAuto::Auto));
    assert_ne!(ltr.text_align, rtl.text_align);
}

#[test]
fn screen_and_interactive_variants_never_match() {
    let system = system();
    let list = system.class_list("p-4 hover:p-8 dark:bg-black sm:flex-row md:p-1 print:p-4");
    let style = list.compute(&NodeContext::default(), &[]);
    assert_eq!(style.padding.top, Some(Length::pt(12.0)));
    assert_eq!(style.background_color, None);
    assert_eq!(style.flex_direction, None);
}

#[test]
fn typed_style_sits_between_normal_and_important_classes() {
    let system = system();
    let inline = [Decl::Padding(
        crate::style::decl::Side::Top,
        Length::pt(30.0),
    )];
    let context = NodeContext::default();
    let normal = system.class_list("pt-2").compute(&context, &inline);
    assert_eq!(normal.padding.top, Some(Length::pt(30.0)));
    let important = system.class_list("pt-2!").compute(&context, &inline);
    assert_eq!(important.padding.top, Some(Length::pt(6.0)));
}

#[test]
fn word_breaking_inherits_and_resets_each_property() {
    let document = Document::from_json(
        br#"{"v":1,"pages":[{"className":"break-all wrap-anywhere","children":[
            {"t":"view","children":[
                {"t":"text","text":"Inherited"},
                {"t":"text","text":"Legacy reset","className":"break-normal"},
                {"t":"text","text":"Wrap reset","className":"wrap-normal"},
                {"t":"text","text":"Typed break reset","style":{"wordBreak":"normal"}},
                {"t":"text","text":"Typed wins","className":"break-keep wrap-anywhere",
                 "style":{"wordBreak":"break-all","overflowWrap":"break-word"}},
                {"t":"text","text":"Important wins","className":"break-keep! wrap-anywhere!",
                 "style":{"wordBreak":"break-all","overflowWrap":"break-word"}},
                {"t":"text","text":"Legacy wrap","className":"break-words"}
            ]}
        ]}]}"#,
    )
    .expect("document");
    let (styles, warnings) =
        crate::style::style_document(&document, &system(), true).expect("valid styles");
    assert!(warnings.is_empty());
    let paragraphs: Vec<_> = styles.pages[0]
        .nodes
        .iter()
        .filter_map(|node| node.text)
        .map(|id| {
            let paragraph = &styles.pools.text(id).paragraph;
            (paragraph.word_break, paragraph.overflow_wrap)
        })
        .collect();
    assert_eq!(
        paragraphs,
        [
            (WordBreak::BreakAll, OverflowWrap::Anywhere),
            (WordBreak::Normal, OverflowWrap::Normal),
            (WordBreak::BreakAll, OverflowWrap::Normal),
            (WordBreak::Normal, OverflowWrap::Anywhere),
            (WordBreak::BreakAll, OverflowWrap::BreakWord),
            (WordBreak::KeepAll, OverflowWrap::Anywhere),
            (WordBreak::BreakAll, OverflowWrap::BreakWord),
        ]
    );
}

#[test]
fn white_space_sets_both_longhands_that_inherit_separately() {
    let document = Document::from_json(
        br#"{"v":1,"pages":[{"className":"whitespace-pre","children":[
            {"t":"view","children":[
                {"t":"text","text":"Inherited"},
                {"t":"text","text":"Wraps","className":"text-wrap"},
                {"t":"text","text":"Collapses","className":"whitespace-normal"},
                {"t":"text","text":"Typed wins","className":"whitespace-nowrap",
                 "style":{"whiteSpace":"pre-wrap"}},
                {"t":"text","text":"Important wins","className":"whitespace-nowrap!",
                 "style":{"whiteSpace":"pre-wrap"}},
                {"t":"text","text":"Truncated","className":"truncate"},
                {"t":"text","text":"Balanced","className":"whitespace-nowrap text-balance"},
                {"t":"text","text":"Pretty","className":"text-pretty"}
            ]}
        ]}]}"#,
    )
    .expect("document");
    let (styles, warnings) =
        crate::style::style_document(&document, &system(), true).expect("valid styles");
    assert!(warnings.is_empty());
    let paragraphs: Vec<_> = styles.pages[0]
        .nodes
        .iter()
        .filter_map(|node| node.text)
        .map(|id| {
            let paragraph = &styles.pools.text(id).paragraph;
            (paragraph.white_space_collapse, paragraph.text_wrap_mode)
        })
        .collect();
    assert_eq!(
        paragraphs,
        [
            (WhiteSpaceCollapse::Preserve, TextWrapMode::NoWrap),
            (WhiteSpaceCollapse::Preserve, TextWrapMode::Wrap),
            (WhiteSpaceCollapse::Collapse, TextWrapMode::Wrap),
            (WhiteSpaceCollapse::Preserve, TextWrapMode::Wrap),
            (WhiteSpaceCollapse::Collapse, TextWrapMode::NoWrap),
            (WhiteSpaceCollapse::Collapse, TextWrapMode::NoWrap),
            // `text-balance` and `text-pretty` are the `text-wrap` shorthand.
            (WhiteSpaceCollapse::Collapse, TextWrapMode::Wrap),
            (WhiteSpaceCollapse::Preserve, TextWrapMode::Wrap),
        ]
    );
}

#[test]
fn percentage_letter_spacing_inherits_as_a_percentage() {
    // CSS Text 4: the computed value keeps the percentage, so each text
    // resolves it against its own font size; `em` resolves where declared.
    let document = Document::from_json(
        br#"{"v":1,"pages":[{"children":[
            {"t":"view","className":"text-[12pt] tracking-[10%]","children":[
                {"t":"text","text":"Own size"},
                {"t":"text","text":"Larger","className":"text-[24pt]"},
                {"t":"text","text":"Typed","style":{"fontSize":6}}
            ]},
            {"t":"view","className":"text-[12pt] tracking-[calc(10%+1pt)]","children":[
                {"t":"text","text":"Mixed","className":"text-[24pt]"}
            ]},
            {"t":"view","className":"text-[12pt] tracking-[0.1em]","children":[
                {"t":"text","text":"Em","className":"text-[24pt]"}
            ]}
        ]}]}"#,
    )
    .expect("document");
    let (styles, warnings) =
        crate::style::style_document(&document, &system(), true).expect("valid styles");
    assert!(warnings.is_empty());
    let spacing: Vec<f32> = styles.pages[0]
        .nodes
        .iter()
        .filter_map(|node| node.text)
        .map(|id| styles.pools.text(id).paragraph.letter_spacing)
        .collect();
    assert_eq!(spacing.len(), 5);
    for (actual, expected) in spacing.into_iter().zip([1.2, 2.4, 0.6, 3.4, 1.2]) {
        assert!((actual - expected).abs() < 1e-4, "{actual} != {expected}");
    }
}

#[test]
fn percentage_letter_spacing_keeps_texts_of_one_size_apart() {
    // The text style pool keys on the resolved spacing: a percentage alone
    // must not make a text share the style of an untracked sibling.
    let document = Document::from_json(
        br#"{"v":1,"pages":[{"children":[
            {"t":"view","className":"text-[12pt]","children":[
                {"t":"text","text":"Plain"},
                {"t":"text","text":"Tracked","className":"tracking-[10%]"},
                {"t":"text","text":"Typed","style":{"letterSpacing":"5%"}}
            ]}
        ]}]}"#,
    )
    .expect("document");
    let (styles, warnings) =
        crate::style::style_document(&document, &system(), true).expect("valid styles");
    assert!(warnings.is_empty());
    let spacing: Vec<f32> = styles.pages[0]
        .nodes
        .iter()
        .filter_map(|node| node.text)
        .map(|id| styles.pools.text(id).paragraph.letter_spacing)
        .collect();
    assert_eq!(spacing.len(), 3);
    for (actual, expected) in spacing.into_iter().zip([0.0, 1.2, 0.6]) {
        assert!((actual - expected).abs() < 1e-4, "{actual} != {expected}");
    }
}

#[test]
fn typed_styles_without_classes_leave_the_class_cache_empty() {
    let system = system();
    let document = crate::ir::Document::from_json(
        br#"{"v":1,"pages":[{"style":{"padding":4,"paddingTop":8,"color":"red"},
            "children":[{"t":"text","text":"Sample","style":{"fontSize":18}}]}]}"#,
    )
    .expect("document");
    let (styles, warnings) =
        crate::style::style_document(&document, &system, true).expect("valid styles");
    assert!(warnings.is_empty());
    let page = &styles.pages[0];
    assert_eq!(page.padding.top, 8.0);
    assert_eq!(page.padding.left, 4.0);
    assert_eq!(page.nodes[0].font_size, 18.0);
    assert_eq!(styles.pools.color(page.nodes[0].color).to_hex(), "#ff0000");
    assert!(
        system
            .shards
            .iter()
            .all(|shard| shard.0.read().expect("class cache").lists.is_empty())
    );
}

#[test]
fn typed_line_height_does_not_act_like_a_leading_class() {
    // A typed `lineHeight` is the plain property: an important font size's
    // paired line height still wins, as in CSS.
    let system = system();
    let inline = [Decl::LineHeight(LineHeight::Multiplier(3.0))];
    let style = system
        .class_list("text-sm!")
        .compute(&NodeContext::default(), &inline);
    assert_ne!(style.line_height, Some(LineHeight::Multiplier(3.0)));
    let plain = system
        .class_list("text-sm")
        .compute(&NodeContext::default(), &inline);
    assert_eq!(plain.line_height, Some(LineHeight::Multiplier(3.0)));
}

#[test]
fn important_font_sizes_keep_typed_values_they_have_no_pair_for() {
    // Tailwind emits `text-sm` without letter spacing or weight and
    // `text-[12pt]` without any paired property, so typed values stay.
    let system = system();
    let inline = [
        Decl::FontWeight(700),
        Decl::LetterSpacing(Length::pt(1.0)),
        Decl::LineHeight(LineHeight::Multiplier(3.0)),
    ];
    let context = NodeContext::default();
    let small = system.class_list("text-sm!").compute(&context, &inline);
    assert_eq!(small.font_weight, Some(700));
    assert_eq!(small.letter_spacing, Some(Length::pt(1.0)));
    assert_ne!(small.line_height, Some(LineHeight::Multiplier(3.0)));
    let arbitrary = system
        .class_list("leading-6 text-[12pt]!")
        .compute(&context, &inline);
    assert_eq!(arbitrary.font_weight, Some(700));
    assert_eq!(arbitrary.letter_spacing, Some(Length::pt(1.0)));
    assert_eq!(arbitrary.line_height, Some(LineHeight::Multiplier(3.0)));
    // A later font size still replaces the pair of an earlier one.
    assert_eq!(style(&system, "text-sm text-[12pt]").line_height, None);
    assert_eq!(
        style(&system, "leading-6 text-sm text-[12pt]").line_height,
        Some(LineHeight::Length(Length::pt(18.0)))
    );
}

#[test]
fn class_lists_are_cached_and_styles_shared_per_context() {
    let system = system();
    let classes = "px-2 py-1 text-sm odd:bg-gray-50 border-b border-gray-200";
    let list = system.class_list(classes);
    assert!(Arc::ptr_eq(&list, &system.class_list(classes)));
    let first = list.resolve(&row(0, 10_000));
    let third = list.resolve(&row(2, 10_000));
    let second = list.resolve(&row(1, 10_000));
    assert!(Arc::ptr_eq(&first, &third));
    assert!(!Arc::ptr_eq(&first, &second));
    let plain = system.class_list("p-4");
    assert!(!plain.is_contextual());
    assert!(Arc::ptr_eq(
        &plain.resolve(&row(0, 2)),
        &plain.resolve(&row(1, 2))
    ));
}

#[test]
fn memoized_and_computed_styles_agree() {
    let system = app_system();
    for classes in [
        "flex gap-4 p-4 text-brand",
        "odd:bg-gray-50 even:bg-white px-2 last:border-b-0 border-b",
        "ps-4 rtl:text-right font-bold",
    ] {
        let list = system.class_list(classes);
        for context in [
            row(0, 3),
            row(1, 3),
            row(2, 3),
            NodeContext::new(1, 3, Direction::Rtl),
        ] {
            assert_eq!(*list.resolve(&context), list.compute(&context, &[]));
        }
    }
}
