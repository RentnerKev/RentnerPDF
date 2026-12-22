//! `aspect-*` classes and `--aspect-*` theme values, as Tailwind CSS reads
//! them.

use std::sync::Arc;

use super::{assert_close, issue, style, system};
use crate::style::StyleSystem;
use crate::style::decl::AspectRatio;
use crate::style::theme::Theme;
use crate::style::units::UnitContext;
use crate::warning::WarningCode;

#[track_caller]
fn assert_ratio(system: &StyleSystem, class: &str, expected: f32) {
    match style(system, class).aspect_ratio {
        Some(AspectRatio::Ratio(ratio)) => assert_close(ratio, expected),
        other => panic!("{class}: {other:?}"),
    }
}

#[test]
fn names_fractions_and_arbitrary_values() {
    let system = system();
    for (class, expected) in [
        ("aspect-square", 1.0),
        ("aspect-video", 16.0 / 9.0),
        ("aspect-3/2", 1.5),
        ("aspect-8.5/11", 8.5 / 11.0),
        ("aspect-[4/3]", 4.0 / 3.0),
        ("aspect-[1.6]", 1.6),
        ("aspect-[calc(4*3+1)/3]", 13.0 / 3.0),
    ] {
        assert_ratio(&system, class, expected);
    }
    let ratio = |class: &str| style(&system, class).aspect_ratio;
    assert_eq!(ratio("aspect-auto"), Some(AspectRatio::Auto));
    assert_eq!(ratio("aspect-[auto]"), Some(AspectRatio::Auto));
    assert_eq!(ratio("aspect-[auto_2/1]"), Some(AspectRatio::AutoOr(2.0)));
    assert_eq!(ratio("aspect-[2/1_auto]"), Some(AspectRatio::AutoOr(2.0)));
    assert_eq!(ratio("aspect-square aspect-auto"), Some(AspectRatio::Auto));
}

#[test]
fn a_ratio_with_a_zero_side_is_automatic() {
    let system = system();
    for class in ["aspect-0/1", "aspect-1/0", "aspect-0/0", "aspect-[0]"] {
        assert_eq!(
            style(&system, class).aspect_ratio,
            Some(AspectRatio::Auto),
            "{class}"
        );
    }
}

#[test]
fn values_tailwind_rejects_are_reported() {
    let system = system();
    for class in [
        "aspect",
        "aspect-2",
        "aspect-wide",
        "aspect-1.3/2",
        "aspect-3/2/50",
        "aspect-[-1/2]",
        "aspect-[10px/2]",
        "aspect-[1/2/3]",
        "aspect-[wide]",
        "-aspect-3/2",
        "aspect-square/50",
    ] {
        let code = issue(&system, class).code;
        assert!(
            matches!(code, WarningCode::UnknownClass | WarningCode::InvalidValue),
            "{class}: {code:?}"
        );
        assert_eq!(
            system
                .class_list(class)
                .compute(&Default::default(), &[])
                .aspect_ratio,
            None
        );
    }
}

#[test]
fn the_theme_names_ratios() {
    let css = "@theme { --aspect-photo: 3 / 2; --aspect-video: 4 / 3; --aspect-odd: wide; }";
    let (theme, _) = Theme::from_sources(UnitContext::default(), &[css]);
    let system = StyleSystem::with_theme(Arc::new(theme));
    assert_ratio(&system, "aspect-photo", 1.5);
    assert_ratio(&system, "aspect-video", 4.0 / 3.0);
    assert_ratio(&system, "aspect-(--aspect-photo)", 1.5);
    issue(&system, "aspect-odd");
}
