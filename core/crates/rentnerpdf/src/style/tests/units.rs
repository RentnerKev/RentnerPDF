//! Units like the browser: px = 0.75 pt, rem = root font size, print units.

use std::sync::Arc;

use super::{assert_close, issue, style, system};
use crate::style::StyleSystem;
use crate::style::decl::{
    GridLine, GridTemplate, LengthOrAuto, LineHeight, Size, Track, TrackBreadth,
};
use crate::style::theme::{Theme, ThemeIssue};
use crate::style::units::{Length, UnitContext};
use crate::warning::WarningCode;

#[test]
fn spacing_scale_renders_like_the_browser_at_100_percent() {
    let system = system();
    // `--spacing: 0.25rem` and 16 px root = 12 pt: `p-4` = 1 rem = 12 pt.
    assert_eq!(style(&system, "p-4").padding.top, Some(Length::pt(12.0)));
    assert_eq!(style(&system, "p-0.5").padding.top, Some(Length::pt(1.5)));
    assert_eq!(style(&system, "p-px").padding.top, Some(Length::pt(0.75)));
    assert_eq!(style(&system, "p-13").padding.top, Some(Length::pt(39.0)));
    assert_eq!(
        style(&system, "-mt-2").margin.top,
        Some(LengthOrAuto::Length(Length::pt(-6.0)))
    );
}

#[test]
fn arbitrary_values_take_print_units() {
    let system = system();
    let width = |classes| style(&system, classes).width;
    let Some(Size::Length(millimetres)) = width("w-[42mm]") else {
        panic!("w-[42mm] is a length");
    };
    assert_close(millimetres.pt, 42.0 * 72.0 / 25.4);
    assert_eq!(width("w-[1in]"), Some(Size::Length(Length::pt(72.0))));
    assert_eq!(width("w-[2pc]"), Some(Size::Length(Length::pt(24.0))));
    let Some(Size::Length(centimetres)) = width("w-[2.54cm]") else {
        panic!("w-[2.54cm] is a length");
    };
    assert_close(centimetres.pt, 72.0);
    let Some(Size::Length(quarters)) = width("w-[4Q]") else {
        panic!("w-[4Q] is a length");
    };
    assert_close(quarters.pt, 72.0 / 25.4);
    assert_eq!(
        style(&system, "text-[10pt]").font_size,
        Some(Length::pt(10.0))
    );
    assert_eq!(
        style(&system, "mt-[1cm]").margin.top,
        Some(LengthOrAuto::Length(Length::pt(72.0 / 2.54)))
    );
}

#[test]
fn calc_stays_linear_and_fractions_are_percentages() {
    let system = system();
    let Some(Size::Length(length)) = style(&system, "w-[calc(100%-20mm)]").width else {
        panic!("calc() is a length");
    };
    assert_close(length.percent, 100.0);
    assert_close(length.pt, -20.0 * 72.0 / 25.4);
    assert_eq!(
        style(&system, "w-1/2").width,
        Some(Size::Length(Length::percent(50.0)))
    );
    assert_eq!(
        style(&system, "w-full").width,
        Some(Size::Length(Length::percent(100.0)))
    );
    assert_eq!(
        style(&system, "w-[2em]").width,
        Some(Size::Length(Length::em(2.0)))
    );
    assert_eq!(style(&system, "w-auto").width, Some(Size::Auto));
}

#[test]
fn typography_scale_and_line_height_pairs() {
    let system = system();
    let small = style(&system, "text-sm");
    assert_eq!(small.font_size, Some(Length::pt(10.5)));
    let Some(LineHeight::Multiplier(multiplier)) = small.line_height else {
        panic!("text-sm pairs a unitless line height");
    };
    assert_close(multiplier, 1.25 / 0.875);
    assert_eq!(
        style(&system, "text-sm/6").line_height,
        Some(LineHeight::Length(Length::pt(18.0)))
    );
    assert_eq!(
        style(&system, "leading-tight").line_height,
        Some(LineHeight::Multiplier(1.25))
    );
    assert_eq!(
        style(&system, "leading-[normal]").line_height,
        Some(LineHeight::Normal)
    );
    assert_eq!(style(&system, "font-bold").font_weight, Some(700));
    assert_eq!(
        style(&system, "tracking-wide").letter_spacing,
        Some(Length::em(0.025))
    );
}

#[test]
fn negative_line_height_lengths_are_invalid_like_negative_numbers() {
    let system = system();
    for class in [
        "leading-[-1]",
        "leading-[-4px]",
        "leading-[-50%]",
        "leading-[calc(-1em-2pt)]",
        "text-sm/[-2pt]",
    ] {
        assert_eq!(
            issue(&system, class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
    // A `calc()` that is positive at large enough font sizes stays valid;
    // the cascade clamps it to zero where it resolves below.
    assert_eq!(
        style(&system, "leading-[calc(2em-4pt)]").line_height,
        Some(LineHeight::Length(Length {
            pt: -4.0,
            percent: 0.0,
            em: 2.0
        }))
    );
    let (_, problems) =
        Theme::from_sources(UnitContext::default(), &["@theme { --leading-x: -4px; }"]);
    let [ThemeIssue::InvalidToken { name, .. }] = problems.as_slice() else {
        panic!("one invalid token: {problems:?}");
    };
    assert_eq!(name, "--leading-x");
}

#[test]
fn negative_font_sizes_are_invalid_like_negative_line_heights() {
    let system = system();
    for class in [
        "text-[-12px]",
        "text-[-50%]",
        "text-[length:-1rem]",
        "text-[calc(-1em-2pt)]",
    ] {
        assert_eq!(
            issue(&system, class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
    // A `calc()` that is positive at large enough parent sizes stays valid;
    // the cascade clamps it to zero where it resolves below.
    assert_eq!(
        style(&system, "text-[calc(2em-4pt)]").font_size,
        Some(Length {
            pt: -4.0,
            percent: 0.0,
            em: 2.0
        })
    );
    let (_, problems) =
        Theme::from_sources(UnitContext::default(), &["@theme { --text-x: -4px; }"]);
    let [ThemeIssue::InvalidToken { name, .. }] = problems.as_slice() else {
        panic!("one invalid token: {problems:?}");
    };
    assert_eq!(name, "--text-x");
}

#[test]
fn clamp_lets_the_minimum_win_over_the_maximum() {
    // CSS Values 4: `clamp(MIN, VAL, MAX)` is `max(MIN, min(VAL, MAX))`.
    let system = system();
    let width = |class| style(&system, class).width;
    assert_eq!(
        width("w-[clamp(20pt,10pt,5pt)]"),
        Some(Size::Length(Length::pt(20.0)))
    );
    assert_eq!(
        width("w-[clamp(5pt,10pt,20pt)]"),
        Some(Size::Length(Length::pt(10.0)))
    );
    assert_eq!(
        width("w-[clamp(5pt,30pt,20pt)]"),
        Some(Size::Length(Length::pt(20.0)))
    );
    assert_eq!(
        width("w-[clamp(5pt,1pt,20pt)]"),
        Some(Size::Length(Length::pt(5.0)))
    );
}

#[test]
fn grid_templates_expand_repeat() {
    let system = system();
    let Some(GridTemplate::Tracks(tracks)) =
        style(&system, "grid-cols-[30mm_1fr_auto]").grid_template_columns
    else {
        panic!("a track list");
    };
    assert_eq!(tracks.len(), 3);
    assert_eq!(tracks.get(1), Some(&Track::Breadth(TrackBreadth::Fr(1.0))));
    let Some(GridTemplate::Tracks(repeated)) =
        style(&system, "grid-cols-[repeat(4,minmax(0,1fr))]").grid_template_columns
    else {
        panic!("a repeated track list");
    };
    assert_eq!(repeated.len(), 4);
    let spans = style(&system, "col-span-2 row-start-3");
    assert_eq!(spans.grid_column_start, Some(GridLine::Span(2)));
    assert_eq!(spans.grid_row_start, Some(GridLine::Line(3)));
}

#[test]
fn rem_follows_the_root_font_size() {
    let units = UnitContext::from_root_font_size_px(20.0);
    let (theme, problems) = Theme::from_sources(units, &[]);
    assert!(problems.is_empty(), "{problems:?}");
    let system = StyleSystem::with_theme(Arc::new(theme));
    assert_eq!(style(&system, "p-4").padding.top, Some(Length::pt(15.0)));
    assert_eq!(
        style(&system, "text-[2rem]").font_size,
        Some(Length::pt(30.0))
    );
    // px stays 0.75 pt.
    assert_eq!(style(&system, "p-px").padding.top, Some(Length::pt(0.75)));
}

#[test]
fn screen_units_have_no_meaning_on_paper() {
    let system = system();
    for class in ["w-[50vw]", "h-[10vh]", "w-[20ch]", "p-[1fr]"] {
        assert_eq!(
            issue(&system, class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
    assert_eq!(
        issue(&system, "w-screen").code,
        WarningCode::UnsupportedClass
    );
}

#[test]
fn calc_preserves_unary_sign_parity_and_grid_rejects_nested_repeat() {
    let context = UnitContext::default();
    use crate::style::values::{Quantity, eval_quantity};
    assert_eq!(
        eval_quantity("calc(- - 2)", &context),
        Some(Quantity::Number(2.0))
    );
    assert_eq!(
        eval_quantity("calc(- - - 2)", &context),
        Some(Quantity::Number(-2.0))
    );
    assert_eq!(
        issue(&system(), "grid-cols-[repeat(2,repeat(2,1fr))]").code,
        WarningCode::InvalidValue
    );
}
