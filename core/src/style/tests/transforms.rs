//! Transform utilities: Tailwind CSS v4 semantics of `rotate-*`, `scale-*`,
//! `skew-*`, `translate-*` and `origin-*`.

use std::sync::Arc;

use super::{issue, issues, style, system};
use crate::display::Affine;
use crate::style::StyleSystem;
use crate::style::theme::Theme;
use crate::style::transform::Transform;
use crate::style::units::UnitContext;
use crate::warning::WarningCode;

fn resolved(system: &StyleSystem, classes: &str) -> Option<Transform> {
    style(system, classes).transform?.resolve(10.0)
}

/// The matrix of a box 100 pt wide and 40 pt tall at (0, 0), whose center is
/// the origin unless a class changes it.
fn matrix(classes: &str) -> [f32; 6] {
    let transform = resolved(&system(), classes)
        .unwrap_or_else(|| panic!("`{classes}` does not transform the box"));
    let matrix = transform.matrix([0.0, 0.0, 100.0, 40.0]);
    matrix
        .unwrap_or_else(|| panic!("`{classes}` hides the box"))
        .0
}

#[track_caller]
fn assert_matrix(classes: &str, expected: [f32; 6]) {
    let actual = matrix(classes);
    let is_close = |(actual, expected): (&f32, &f32)| (actual - expected).abs() < 1e-3;
    assert!(
        actual.iter().zip(&expected).all(is_close),
        "`{classes}`: expected {expected:?}, got {actual:?}"
    );
}

#[test]
fn rotations_turn_clockwise_around_the_center() {
    assert_matrix("rotate-90", [0.0, 1.0, -1.0, 0.0, 70.0, -30.0]);
    assert_matrix("-rotate-90", [0.0, -1.0, 1.0, 0.0, 30.0, 70.0]);
    assert_matrix("rotate-180", [-1.0, 0.0, 0.0, -1.0, 100.0, 40.0]);
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let turned = [half, half, -half, half, 28.787, -29.497];
    for classes in [
        "rotate-45",
        "rotate-[45deg]",
        "rotate-[0.125turn]",
        "rotate-[50grad]",
        "-rotate-[-45deg]",
        "rotate-[-315deg]",
    ] {
        assert_matrix(classes, turned);
    }
}

#[test]
fn scales_have_a_factor_for_each_axis() {
    assert_matrix("scale-50", [0.5, 0.0, 0.0, 0.5, 25.0, 10.0]);
    assert_matrix("scale-[1.5]", [1.5, 0.0, 0.0, 1.5, -25.0, -10.0]);
    assert_matrix("scale-[150%]", [1.5, 0.0, 0.0, 1.5, -25.0, -10.0]);
    assert_matrix("scale-[1.5_0.5]", [1.5, 0.0, 0.0, 0.5, -25.0, 10.0]);
    assert_matrix("scale-x-50", [0.5, 0.0, 0.0, 1.0, 25.0, 0.0]);
    assert_matrix("scale-y-[25%]", [1.0, 0.0, 0.0, 0.25, 0.0, 15.0]);
    // Mirrored.
    assert_matrix("-scale-x-100", [-1.0, 0.0, 0.0, 1.0, 100.0, 0.0]);
    assert_matrix("-scale-100", [-1.0, 0.0, 0.0, -1.0, 100.0, 40.0]);
    assert_matrix("-scale-[2]", [-2.0, 0.0, 0.0, -2.0, 150.0, 60.0]);
}

#[test]
fn an_axis_keeps_the_factor_of_the_other_one() {
    assert_matrix("scale-50 scale-x-75", [0.75, 0.0, 0.0, 0.5, 12.5, 10.0]);
    assert_matrix("scale-[2_3] scale-x-50", [0.5, 0.0, 0.0, 3.0, 25.0, -40.0]);
    // The last class wins, as everywhere.
    assert_matrix("scale-x-75 scale-50", [0.5, 0.0, 0.0, 0.5, 25.0, 10.0]);
    assert_matrix("translate-4 translate-y-0", [1.0, 0.0, 0.0, 1.0, 12.0, 0.0]);
}

#[test]
fn translations_refer_to_the_box_itself() {
    let moved = |x: f32, y: f32| [1.0, 0.0, 0.0, 1.0, x, y];
    assert_matrix("translate-4", moved(12.0, 12.0));
    assert_matrix("translate-x-1/2", moved(50.0, 0.0));
    assert_matrix("-translate-1/2", moved(-50.0, -20.0));
    assert_matrix("-translate-x-full translate-y-px", moved(-100.0, 0.75));
    assert_matrix("translate-x-[10mm]", moved(28.346, 0.0));
    assert_matrix("translate-y-[2em]", moved(0.0, 20.0));
    assert_matrix("-translate-y-[calc(50%-4pt)]", moved(0.0, -16.0));
}

#[test]
fn skews_slant_the_box() {
    assert_matrix("skew-x-45", [1.0, 0.0, 1.0, 1.0, -20.0, 0.0]);
    assert_matrix("-skew-y-45", [1.0, -1.0, 0.0, 1.0, 0.0, 50.0]);
    // `skewX(45deg) skewY(45deg)`, not `skew(45deg, 45deg)`.
    assert_matrix("skew-45", [2.0, 1.0, 1.0, 1.0, -70.0, -50.0]);
}

#[test]
fn the_origin_stays_where_it_is() {
    for (class, x, y) in [
        ("origin-center", 50.0, 20.0),
        ("origin-top", 50.0, 0.0),
        ("origin-top-right", 100.0, 0.0),
        ("origin-right", 100.0, 20.0),
        ("origin-bottom-right", 100.0, 40.0),
        ("origin-bottom", 50.0, 40.0),
        ("origin-bottom-left", 0.0, 40.0),
        ("origin-left", 0.0, 20.0),
        ("origin-top-left", 0.0, 0.0),
        ("origin-[25%_75%]", 25.0, 30.0),
        ("origin-[10pt]", 10.0, 20.0),
        ("origin-[top_right]", 100.0, 0.0),
        ("origin-[bottom]", 50.0, 40.0),
    ] {
        // A quarter turn moves a point (x, y) to (e - y, f + x).
        let expected = [0.0, 1.0, -1.0, 0.0, x + y, y - x];
        assert_matrix(&format!("rotate-90 {class}"), expected);
    }
}

#[test]
fn the_properties_apply_in_the_order_of_css() {
    // Skewed, scaled, turned, then moved along the axes of the page.
    let classes = "origin-top-left translate-x-[10pt] rotate-90 scale-x-200 skew-x-45";
    assert_matrix(classes, [0.0, 2.0, -1.0, 2.0, 10.0, 0.0]);
    assert_matrix(
        "skew-x-45 scale-x-200 rotate-90 translate-x-[10pt] origin-top-left",
        [0.0, 2.0, -1.0, 2.0, 10.0, 0.0],
    );
}

#[test]
fn none_removes_a_property() {
    for classes in [
        "",
        "origin-top",
        "transform",
        "transform-gpu transform-cpu",
        "rotate-45! rotate-none!",
        "scale-50! scale-none!",
        "translate-4! translate-none!",
        "skew-3! transform-none!",
    ] {
        assert_eq!(resolved(&system(), classes), None, "`{classes}`");
    }
    // `transform-none` only resets what Tailwind writes to `transform`.
    assert_matrix(
        "scale-50! transform-none!",
        [0.5, 0.0, 0.0, 0.5, 25.0, 10.0],
    );
}

#[test]
fn a_box_without_area_has_no_matrix() {
    for classes in ["scale-0", "scale-x-0", "skew-x-[90deg]", "scale-[1e30]"] {
        let transform = resolved(&system(), classes).expect("a transform");
        assert_eq!(transform.matrix([0.0, 0.0, 100.0, 40.0]), None);
    }
    let still = resolved(&system(), "rotate-0 scale-100").expect("a transform");
    let identity = Affine([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    assert_eq!(still.matrix([5.0, 7.0, 100.0, 40.0]), Some(identity));
}

#[test]
fn a_theme_can_name_values() {
    let css = "@theme {
        --rotate-stamp: -12deg;
        --scale-tiny: 25%;
        --skew-lean: 45deg;
        --transform-origin-pin: 0 100%;
    }";
    let (theme, issues) = Theme::from_sources(UnitContext::default(), &[css]);
    assert!(issues.is_empty(), "{issues:?}");
    let system = StyleSystem::with_theme(Arc::new(theme));
    for (named, arbitrary) in [
        ("rotate-stamp", "rotate-[-12deg]"),
        ("-rotate-stamp", "rotate-[12deg]"),
        ("scale-tiny", "scale-25"),
        ("scale-y-tiny", "scale-y-25"),
        ("skew-x-lean", "skew-x-45"),
        ("rotate-6 origin-pin", "rotate-6 origin-bottom-left"),
        ("rotate-(--rotate-stamp)", "-rotate-12"),
    ] {
        assert!(resolved(&system, named).is_some(), "`{named}`");
        assert_eq!(resolved(&system, named), resolved(&system, arbitrary));
    }
}

#[test]
fn invalid_values_are_reported() {
    for class in [
        "rotate-[45]",
        "rotate-[10mm]",
        "rotate-4.5",
        "rotate-foo",
        "scale-1.5",
        "scale-[2mm]",
        "scale-[1_x]",
        "-scale-[1_2]",
        "skew-foo",
        "translate-[red]",
        "translate-x-1/0",
        "origin-[10pt_10pt_10pt]",
        "origin-[right_10pt_bottom_10pt]",
        "origin-middle",
        "-origin-top",
        "rotate-45/50",
    ] {
        let issue = issue(&system(), class);
        assert_ne!(issue.code, WarningCode::UnsupportedClass, "`{class}`");
    }
}

#[test]
fn three_dimensional_transforms_are_unsupported() {
    for class in [
        "rotate-x-45",
        "-rotate-y-12",
        "rotate-z-45",
        "rotate-[1_1_0_45deg]",
        "scale-z-50",
        "scale-3d",
        "scale-[1_1_2]",
        "translate-z-4",
        "translate-3d",
        "transform-3d",
        "perspective-near",
        "backface-hidden",
        "transform-[rotate(3deg)]",
    ] {
        let issues = issues(&system(), class);
        assert!(
            matches!(issues.as_slice(), [issue] if issue.code == WarningCode::UnsupportedClass),
            "`{class}`: {issues:?}"
        );
    }
}
