//! Shadow utilities: Tailwind CSS v4 semantics of `shadow-*`,
//! `inset-shadow-*`, `ring-*`, `inset-ring-*` and `ring-offset-*`.

use std::sync::Arc;

use super::{app_system, issue, style, system};
use crate::style::shadow::{BoxShadow, MAX_SHADOWS};
use crate::style::theme::Theme;
use crate::style::units::UnitContext;
use crate::style::{Rgba, StyleSystem};
use crate::warning::WarningCode;

const TEXT: Rgba = Rgba::new(0.0, 0.0, 1.0, 1.0);

fn resolve(system: &StyleSystem, classes: &str) -> Vec<BoxShadow> {
    style(system, classes)
        .shadow
        .unwrap_or_else(|| panic!("`{classes}` sets no shadow"))
        .resolve(TEXT, 10.0)
}

/// The shadows of a box with blue 10 pt text in paint order, as CSS in points.
fn shadows(classes: &str) -> Vec<String> {
    describe(&resolve(&app_system(), classes))
}

fn describe(shadows: &[BoxShadow]) -> Vec<String> {
    shadows
        .iter()
        .map(|shadow| {
            let BoxShadow {
                inset,
                offset: [x, y],
                blur,
                spread,
                color,
            } = shadow;
            let inset = if *inset { "inset " } else { "" };
            format!("{inset}{x} {y} {blur} {spread} {}", color.to_hex())
        })
        .collect()
}

#[test]
fn sizes_of_the_theme() {
    for (class, expected) in [
        ("shadow-2xs", vec!["0 0.75 0 0 #0000000d"]),
        ("shadow-xs", vec!["0 0.75 1.5 0 #0000000d"]),
        // The first shadow of a value is the topmost one, so it comes last.
        (
            "shadow-md",
            vec!["0 1.5 3 -1.5 #0000001a", "0 3 4.5 -0.75 #0000001a"],
        ),
        ("shadow-2xl", vec!["0 18.75 37.5 -9 #00000040"]),
        (
            "shadow",
            vec!["0 0.75 1.5 -0.75 #0000001a", "0 0.75 2.25 0 #0000001a"],
        ),
        ("shadow-inner", vec!["inset 0 1.5 3 0 #0000000d"]),
        ("inset-shadow-2xs", vec!["inset 0 0.75 0 0 #0000000d"]),
        ("inset-shadow-sm", vec!["inset 0 1.5 3 0 #0000000d"]),
    ] {
        assert_eq!(shadows(class), expected, "{class}");
    }
}

#[test]
fn colors_and_opacities() {
    for (classes, expected) in [
        ("shadow-2xs shadow-brand", "0 0.75 0 0 #0f766e"),
        ("shadow-brand shadow-2xs", "0 0.75 0 0 #0f766e"),
        ("shadow-2xs shadow-brand/50", "0 0.75 0 0 #0f766e80"),
        ("shadow-2xs shadow-[#ff0000]", "0 0.75 0 0 #ff0000"),
        (
            "shadow-2xs shadow-(color:--color-brand)",
            "0 0.75 0 0 #0f766e",
        ),
        ("shadow-2xs shadow-current", "0 0.75 0 0 #0000ff"),
        // The modifier of a size replaces the opacity of its color.
        ("shadow-2xs/50", "0 0.75 0 0 #00000080"),
        ("shadow-2xs/[0.2]", "0 0.75 0 0 #00000033"),
        ("shadow-2xs/50 shadow-brand", "0 0.75 0 0 #0f766e80"),
        ("shadow-2xs/50 shadow-brand/50", "0 0.75 0 0 #0f766e40"),
        (
            "shadow-2xs shadow-brand shadow-initial",
            "0 0.75 0 0 #0000000d",
        ),
        (
            "inset-shadow-2xs inset-shadow-brand",
            "inset 0 0.75 0 0 #0f766e",
        ),
    ] {
        assert_eq!(shadows(classes), [expected], "{classes}");
    }
    // Without a size there is nothing to color.
    assert!(shadows("shadow-brand").is_empty());
    assert!(shadows("shadow-md shadow-transparent").is_empty());
}

#[test]
fn arbitrary_shadows() {
    for (class, expected) in [
        (
            "shadow-[0_2px_8px_rgb(0_0_0/0.2)]",
            vec!["0 1.5 6 0 #00000033"],
        ),
        ("shadow-[1pt_-2pt]", vec!["1 -2 0 0 #0000ff"]),
        (
            "shadow-[red_0_1em_0_2pt_inset]",
            vec!["inset 0 10 0 2 #ff0000"],
        ),
        (
            "shadow-[0_0_1pt_#f00,0_0_calc(1pt+1pt)_#0f0]",
            vec!["0 0 2 0 #00ff00", "0 0 1 0 #ff0000"],
        ),
        ("shadow-[0_1pt_#000]/25", vec!["0 1 0 0 #00000040"]),
        ("inset-shadow-[0_1pt_#000]", vec!["inset 0 1 0 0 #000000"]),
        (
            "shadow-(--inset-shadow-2xs)",
            vec!["inset 0 0.75 0 0 #0000000d"],
        ),
        // Sharp shadows of the size of the box are behind it.
        ("shadow-[0_0_#000]", vec![]),
        ("shadow-[0_0_0_-2pt_#000]", vec![]),
    ] {
        assert_eq!(shadows(class), expected, "{class}");
    }
    let many = |count: usize| format!("shadow-[{}]", vec!["0_1px_red"; count].join(","));
    assert_eq!(shadows(&many(MAX_SHADOWS)).len(), MAX_SHADOWS);
    for class in [
        "shadow-[0]",
        "shadow-[0_1px_2px_3px_4px]",
        "shadow-[0_red_1px]",
        "shadow-[0_1px_-2px]",
        "shadow-[0_10%]",
        "shadow-[0_1px_red_blue]",
        "shadow-[0_1px,]",
        "shadow-huge",
        "shadow-none/50",
        "shadow-md/huge",
        &many(MAX_SHADOWS + 1),
    ] {
        assert_eq!(
            issue(&system(), class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
    for class in [
        "shadow-inherit",
        "ring-inherit",
        "shadow-[0_1px_lab(50%_0_0)]",
    ] {
        assert_eq!(
            issue(&system(), class).code,
            WarningCode::UnsupportedClass,
            "{class}"
        );
    }
}

#[test]
fn rings_and_their_offsets() {
    for (classes, expected) in [
        ("ring", vec!["0 0 0 0.75 #0000ff"]),
        ("ring-2 ring-brand", vec!["0 0 0 1.5 #0f766e"]),
        ("ring-brand/50 ring-[3pt]", vec!["0 0 0 3 #0f766e80"]),
        ("inset-ring", vec!["inset 0 0 0 0.75 #0000ff"]),
        (
            "inset-ring-2 inset-ring-black",
            vec!["inset 0 0 0 1.5 #000000"],
        ),
        (
            "ring-2 ring-inset ring-black",
            vec!["inset 0 0 0 1.5 #000000"],
        ),
        // The ring starts outside of its offset, which is on top of it.
        (
            "ring-2 ring-offset-4 ring-black",
            vec!["0 0 0 4.5 #000000", "0 0 0 3 #ffffff"],
        ),
        (
            "ring-offset-2 ring-offset-brand shadow-none",
            vec!["0 0 0 1.5 #0f766e"],
        ),
        ("ring-0", vec![]),
        ("ring-offset-2", vec![]),
        ("ring-2 ring-transparent", vec![]),
        // As in Tailwind, all of them add up, the outer shadows at the back.
        (
            "inset-shadow-2xs inset-ring ring ring-offset-1 shadow-2xs",
            vec![
                "0 0.75 0 0 #0000000d",
                "0 0 0 1.5 #0000ff",
                "0 0 0 0.75 #ffffff",
                "inset 0 0 0 0.75 #0000ff",
                "inset 0 0.75 0 0 #0000000d",
            ],
        ),
    ] {
        assert_eq!(shadows(classes), expected, "{classes}");
    }
    for class in [
        "ring-2/50",
        "ring/50",
        "ring-[-1px]",
        "ring-[10%]",
        "ring-offset",
        "ring-offset-huge",
        "inset-ring-1.5",
    ] {
        assert_eq!(
            issue(&system(), class).code,
            WarningCode::InvalidValue,
            "{class}"
        );
    }
}

#[test]
fn the_last_class_wins() {
    for (classes, expected) in [
        ("shadow-md shadow-2xs", vec!["0 0.75 0 0 #0000000d"]),
        ("shadow-md shadow-none", vec![]),
        ("ring-4 ring-1", vec!["0 0 0 0.75 #0000ff"]),
        ("shadow-2xs/50 shadow-2xs", vec!["0 0.75 0 0 #0000000d"]),
    ] {
        assert_eq!(shadows(classes), expected, "{classes}");
    }
}

#[test]
fn shadows_of_an_app_theme() {
    let css = "
        @theme {
            --shadow-card: 0 1pt var(--color-red-500), 0 2pt 4pt #000;
            --default-ring-width: 3pt;
            --default-ring-color: #00ff00;
        }
    ";
    let (theme, issues) = Theme::from_sources(UnitContext::default(), &[css]);
    assert!(issues.is_empty(), "{issues:?}");
    let system = StyleSystem::with_theme(Arc::new(theme));
    assert_eq!(
        describe(&resolve(&system, "shadow-card")),
        ["0 2 4 0 #000000", "0 1 0 0 #fb2c36"]
    );
    assert_eq!(describe(&resolve(&system, "ring")), ["0 0 0 3 #00ff00"]);
    assert_eq!(
        describe(&resolve(&system, "ring ring-black inset-ring")),
        ["0 0 0 3 #000000", "inset 0 0 0 0.75 #0000ff"]
    );
}
