#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use common::{assert_close, engine, hex, style};
use rentnerpdf_spike_classname_tailwind::{
    Align, BreakBetween, BreakInside, Color, Display, Distribute, FlexDirection, FontStyle,
    GamutMapping, GridLine, GridTemplate, Hyphens, Length, LengthOrAuto, LineHeight,
    NumericVariant, PT_PER_MM, Size, TextAlign, Track, TrackBreadth, parse_color,
};

#[test]
fn spacing_uses_browser_units() {
    let engine = engine();
    let style = style(&engine, "p-4 px-px mt-0.5 gap-x-2.5");
    // p-4 = 1rem = 16px = 12pt; px = 1px = 0.75pt.
    assert_eq!(style.padding.top, Some(Length::pt(12.0)));
    assert_eq!(style.padding.left, Some(Length::pt(0.75)));
    assert_eq!(
        style.margin.top,
        Some(LengthOrAuto::Length(Length::pt(1.5)))
    );
    assert_eq!(style.column_gap, Some(Length::pt(7.5)));
    assert_eq!(style.row_gap, None);
}

#[test]
fn spacing_rejects_non_quarter_steps() {
    let engine = engine();
    let resolved = engine.parse_uncached("p-1.3");
    assert_eq!(resolved.warnings().len(), 1);
}

#[test]
fn theme_spacing_keys_and_page_margin() {
    let engine = engine();
    let style = style(&engine, "px-page");
    assert_close(style.padding.left.unwrap().pt, 20.0 * PT_PER_MM);
}

#[test]
fn sizing_with_fractions_full_and_keywords() {
    let engine = engine();
    let style = style(&engine, "w-1/2 h-full min-w-0 max-w-md basis-1/3 size-fit");
    assert_eq!(style.width, Some(Size::FitContent));
    assert_eq!(style.height, Some(Size::FitContent));
    assert_eq!(style.min_width, Some(Size::Length(Length::ZERO)));
    // --container-md = 28rem = 336pt.
    assert_eq!(style.max_width, Some(Size::Length(Length::pt(336.0))));
    let Some(Size::Length(basis)) = style.flex_basis else {
        panic!("basis");
    };
    assert_close(basis.percent, 100.0 / 3.0);
    let style = common::style(&engine, "w-full max-w-none w-1/2");
    assert_eq!(style.width, Some(Size::Length(Length::percent(50.0))));
    assert_eq!(style.max_width, Some(Size::None));
}

#[test]
fn arbitrary_print_units() {
    let engine = engine();
    let style = style(&engine, "w-[42mm] text-[10pt] mt-[1cm] p-[0.5in] h-[3pc]");
    let Some(Size::Length(width)) = style.width else {
        panic!("width");
    };
    assert_close(width.pt, 42.0 * 72.0 / 25.4);
    assert_eq!(style.font_size, Some(Length::pt(10.0)));
    let Some(LengthOrAuto::Length(margin)) = style.margin.top else {
        panic!("margin");
    };
    assert_close(margin.pt, 72.0 / 2.54);
    assert_eq!(style.padding.left, Some(Length::pt(36.0)));
    assert_eq!(style.height, Some(Size::Length(Length::pt(36.0))));
}

#[test]
fn arbitrary_calc_stays_linear() {
    let engine = engine();
    let style = style(&engine, "w-[calc(100%-20mm)] ml-[calc(2*var(--spacing))]");
    let Some(Size::Length(width)) = style.width else {
        panic!("width");
    };
    assert_close(width.percent, 100.0);
    assert_close(width.pt, -20.0 * PT_PER_MM);
    assert_eq!(
        style.margin.left,
        Some(LengthOrAuto::Length(Length::pt(6.0)))
    );
}

#[test]
fn negative_values() {
    let engine = engine();
    let style = style(
        &engine,
        "-mt-2 -top-1/2 -tracking-wide -order-1 -col-start-1",
    );
    assert_eq!(
        style.margin.top,
        Some(LengthOrAuto::Length(Length::pt(-6.0)))
    );
    assert_eq!(
        style.inset.top,
        Some(LengthOrAuto::Length(Length::percent(-50.0)))
    );
    assert_eq!(style.letter_spacing, Some(Length::em(-0.025)));
    assert_eq!(style.order, Some(-1));
    assert_eq!(style.grid_column_start, Some(GridLine::Line(-1)));
    // Padding has no negative form.
    assert_eq!(engine.parse_uncached("-p-4").warnings().len(), 1);
}

#[test]
fn flex_utilities() {
    let engine = engine();
    let style = style(
        &engine,
        "flex flex-col items-center justify-between self-end flex-1 shrink-0 flex-wrap",
    );
    assert_eq!(style.display, Some(Display::Flex));
    assert_eq!(style.flex_direction, Some(FlexDirection::Column));
    assert_eq!(style.align_items, Some(Align::Center));
    assert_eq!(style.justify_content, Some(Distribute::SpaceBetween));
    assert_eq!(style.align_self, Some(Align::End));
    assert_eq!(style.flex_grow, Some(1.0));
    assert_eq!(style.flex_shrink, Some(0.0));
    assert_eq!(style.flex_basis, Some(Size::Length(Length::percent(0.0))));
}

#[test]
fn grid_track_lists() {
    let engine = engine();
    let style = style(
        &engine,
        "grid grid-cols-[30mm_1fr_auto] col-span-2 grid-rows-2",
    );
    let Some(GridTemplate::Tracks(columns)) = style.grid_template_columns.clone() else {
        panic!("columns");
    };
    assert_eq!(columns.len(), 3);
    let Track::Breadth(TrackBreadth::Length(first)) = columns[0] else {
        panic!("first track");
    };
    assert_close(first.pt, 30.0 * PT_PER_MM);
    assert_eq!(columns[1], Track::Breadth(TrackBreadth::Fr(1.0)));
    assert_eq!(columns[2], Track::Breadth(TrackBreadth::Auto));
    assert_eq!(style.grid_column_start, Some(GridLine::Span(2)));
    let Some(GridTemplate::Tracks(rows)) = style.grid_template_rows else {
        panic!("rows");
    };
    assert_eq!(
        rows[0],
        Track::MinMax(TrackBreadth::Length(Length::ZERO), TrackBreadth::Fr(1.0))
    );
    let style = common::style(&engine, "grid-cols-[repeat(3,minmax(0,1fr))_25mm]");
    let Some(GridTemplate::Tracks(columns)) = style.grid_template_columns else {
        panic!("repeat");
    };
    assert_eq!(columns.len(), 4);
}

#[test]
fn palette_classes_use_tailwind_theme_values() {
    // Plumbing check; the color math itself is cross-checked in tests/colors.rs.
    let engine = engine();
    for (class, oklch) in [
        ("bg-gray-50", "oklch(98.5% 0.002 247.839)"),
        ("bg-gray-900", "oklch(21% 0.034 264.665)"),
        ("bg-teal-700", "oklch(51.1% 0.096 186.391)"),
        ("bg-red-500", "oklch(63.7% 0.237 25.331)"),
    ] {
        let expected = parse_color(oklch, GamutMapping::Css4).unwrap();
        assert_eq!(
            style(&engine, class).background_color,
            Some(expected),
            "{class}"
        );
    }
}

#[test]
fn colors_opacity_and_special_values() {
    let engine = engine();
    let style = style(
        &engine,
        "bg-brand/50 text-white border-current/25 decoration-red-500",
    );
    assert_eq!(hex(style.background_color), "#0f766e80");
    assert_eq!(hex(style.color), "#ffffff");
    assert_eq!(style.border_color.top, Some(Color::Current { alpha: 0.25 }));
    assert!(style.text_decoration_color.is_some());
    let style = common::style(
        &engine,
        "bg-transparent text-[#0f766e]/[0.25] bg-red-500/[35%]",
    );
    assert_eq!(hex(style.color), "#0f766e40");
    assert_eq!(hex(style.background_color).len(), 9);
}

#[test]
fn typography() {
    let engine = engine();
    let style = style(
        &engine,
        "text-sm font-bold font-mono leading-tight tracking-wide text-right italic uppercase tabular-nums hyphens-auto",
    );
    assert_eq!(style.font_size, Some(Length::pt(10.5)));
    assert_eq!(style.font_weight, Some(700));
    assert!(
        style
            .font_family
            .as_ref()
            .is_some_and(|family| family.iter().any(|name| &**name == "monospace"))
    );
    // `leading-tight` comes after `text-sm` and wins over its paired line height.
    assert_eq!(style.line_height, Some(LineHeight::Multiplier(1.25)));
    assert_eq!(style.letter_spacing, Some(Length::em(0.025)));
    assert_eq!(style.text_align, Some(TextAlign::Right));
    assert_eq!(style.font_style, Some(FontStyle::Italic));
    assert_eq!(style.numeric_variant, Some(NumericVariant::TabularNums));
    assert_eq!(style.hyphens, Some(Hyphens::Auto));
}

#[test]
fn text_size_pairs_and_modifiers() {
    let engine = engine();
    let style = style(&engine, "text-sm");
    let Some(LineHeight::Multiplier(multiplier)) = style.line_height else {
        panic!("line height");
    };
    assert_close(multiplier, 1.25 / 0.875);
    let style = common::style(&engine, "text-sm/6");
    assert_eq!(
        style.line_height,
        Some(LineHeight::Length(Length::pt(18.0)))
    );
    let style = common::style(&engine, "text-title");
    assert_eq!(style.font_size, Some(Length::pt(21.0)));
    assert_eq!(style.line_height, Some(LineHeight::Multiplier(1.2)));
    let style = common::style(&engine, "text-[10pt]/[1.3]");
    assert_eq!(style.line_height, Some(LineHeight::Multiplier(1.3)));
}

#[test]
fn borders_and_radius() {
    let engine = engine();
    let style = style(
        &engine,
        "border border-b-2 border-x-[0.5pt] border-gray-200 border-dashed rounded-lg rounded-tl-none",
    );
    assert_eq!(style.border_width.top, Some(Length::pt(0.75)));
    assert_eq!(style.border_width.bottom, Some(Length::pt(1.5)));
    assert_eq!(style.border_width.left, Some(Length::pt(0.5)));
    assert_eq!(hex(style.border_color.right), "#e5e7eb");
    assert_eq!(style.border_radius.top_left, Some(Length::ZERO));
    assert_eq!(style.border_radius.bottom_right, Some(Length::pt(6.0)));
    let style = common::style(&engine, "rounded rounded-t-full");
    assert_eq!(style.border_radius.bottom_left, Some(Length::pt(3.0)));
    assert_eq!(
        style.border_radius.top_left.map(|radius| radius.pt),
        Some(f32::INFINITY)
    );
}

#[test]
fn variables_resolve_against_theme_tokens() {
    let engine = engine();
    let style = style(
        &engine,
        "text-(--color-brand) bg-(--rentner-surface) w-(length:--spacing-page)",
    );
    assert_eq!(hex(style.color), "#0f766e");
    // Paper default for the shared --rentner-surface token.
    assert_eq!(hex(style.background_color), "#ffffff");
    let Some(Size::Length(width)) = style.width else {
        panic!("width");
    };
    assert_close(width.pt, 20.0 * PT_PER_MM);
    let resolved = engine.parse_uncached("text-(--color-missing)");
    assert_eq!(resolved.warnings().len(), 1);
}

#[test]
fn print_utilities() {
    let engine = engine();
    let style = style(
        &engine,
        "break-inside-avoid break-before-page widows-2 orphans-3 repeat-header",
    );
    assert_eq!(style.break_inside, Some(BreakInside::Avoid));
    assert_eq!(style.break_before, Some(BreakBetween::Page));
    assert_eq!(style.widows, Some(2));
    assert_eq!(style.orphans, Some(3));
    assert_eq!(style.repeat_header, Some(true));
    // keep-with-next is break-after: avoid, so the last of the two wins.
    let style = common::style(&engine, "break-after-page keep-with-next");
    assert_eq!(style.break_after, Some(BreakBetween::Avoid));
    let style = common::style(&engine, "keep-with-next break-after-page");
    assert_eq!(style.break_after, Some(BreakBetween::Page));
}

#[test]
fn safe_arbitrary_properties() {
    let engine = engine();
    let style = style(&engine, "[orphans:4] [break-inside:avoid] widows-[3]");
    assert_eq!(style.orphans, Some(4));
    assert_eq!(style.widows, Some(3));
    assert_eq!(style.break_inside, Some(BreakInside::Avoid));
    let resolved = engine.parse_uncached("[mask-image:url(x)]");
    assert_eq!(resolved.warnings().len(), 1);
}

#[test]
fn root_font_size_is_configurable() {
    use rentnerpdf_spike_classname_tailwind::{StyleEngine, Theme, ThemeOptions, UnitContext};
    let theme = Theme::rentnerpdf_default(ThemeOptions {
        units: UnitContext::from_root_font_size_px(20.0),
        ..ThemeOptions::default()
    });
    let engine = StyleEngine::new(theme);
    let style = style(&engine, "p-4 text-base");
    assert_eq!(style.padding.top, Some(Length::pt(15.0)));
    assert_eq!(style.font_size, Some(Length::pt(15.0)));
}

#[test]
fn every_static_utility_resolves() {
    let engine = engine();
    for name in rentnerpdf_spike_classname_tailwind::support::static_utilities() {
        assert!(engine.parse_uncached(name).warnings().is_empty(), "{name}");
    }
}
