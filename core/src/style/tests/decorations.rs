//! `decoration-*` and `underline-offset-*` classes, as Tailwind CSS reads
//! them.

use super::{assert_close, hex, issue, style, system};
use crate::style::decl::{LengthOrAuto, TextDecorationStyle};
use crate::style::units::Length;
use crate::warning::WarningCode;

fn length(value: Option<LengthOrAuto>) -> Length {
    match value {
        Some(LengthOrAuto::Length(length)) => length,
        other => panic!("expected a length, got {other:?}"),
    }
}

#[test]
fn one_root_sets_style_thickness_and_color() {
    let system = system();
    let combined = style(&system, "decoration-wavy decoration-2 decoration-red-500");
    assert_eq!(
        combined.text_decoration_style,
        Some(TextDecorationStyle::Wavy)
    );
    assert_close(length(combined.text_decoration_thickness).pt, 1.5);
    assert_eq!(hex(combined.text_decoration_color), "#fb2c36");
    for (class, expected) in [
        ("decoration-solid", TextDecorationStyle::Solid),
        ("decoration-double", TextDecorationStyle::Double),
        ("decoration-dotted", TextDecorationStyle::Dotted),
        ("decoration-dashed", TextDecorationStyle::Dashed),
    ] {
        assert_eq!(style(&system, class).text_decoration_style, Some(expected));
    }
}

#[test]
fn thicknesses_are_whole_pixels_or_arbitrary_lengths() {
    let system = system();
    for (class, pt, em, percent) in [
        ("decoration-0", 0.0, 0.0, 0.0),
        ("decoration-4", 3.0, 0.0, 0.0),
        ("decoration-13", 9.75, 0.0, 0.0),
        ("decoration-[2pt]", 2.0, 0.0, 0.0),
        ("decoration-[0.25em]", 0.0, 0.25, 0.0),
        ("decoration-[10%]", 0.0, 0.0, 10.0),
        ("decoration-[length:3px]", 2.25, 0.0, 0.0),
    ] {
        let thickness = length(style(&system, class).text_decoration_thickness);
        assert_close(thickness.pt, pt);
        assert_close(thickness.em, em);
        assert_close(thickness.percent, percent);
    }
    for class in ["decoration-2 decoration-auto", "decoration-from-font"] {
        let thickness = style(&system, class).text_decoration_thickness;
        assert_eq!(thickness, Some(LengthOrAuto::Auto), "{class}");
    }
    let color = style(&system, "decoration-[#00f]/50");
    assert_eq!(hex(color.text_decoration_color), "#0000ff80");
    assert_eq!(color.text_decoration_thickness, None);
}

#[test]
fn offsets_can_be_negative() {
    let system = system();
    for (class, pt, percent) in [
        ("underline-offset-4", 3.0, 0.0),
        ("-underline-offset-2", -1.5, 0.0),
        ("underline-offset-[-2pt]", -2.0, 0.0),
        ("-underline-offset-[10%]", 0.0, -10.0),
    ] {
        let offset = length(style(&system, class).text_underline_offset);
        assert_close(offset.pt, pt);
        assert_close(offset.percent, percent);
    }
    let auto = style(&system, "underline-offset-4 underline-offset-auto");
    assert_eq!(auto.text_underline_offset, Some(LengthOrAuto::Auto));
}

#[test]
fn values_tailwind_rejects_are_reported() {
    let system = system();
    for class in [
        "decoration",
        "decoration-1.5",
        "decoration-2/50",
        "decoration-[2px]/50",
        "decoration-[-2px]",
        "decoration-thick",
        "-decoration-2",
        "underline-offset",
        "underline-offset-1.5",
        "underline-offset-[red]",
        "underline-offset-2/3",
    ] {
        let code = issue(&system, class).code;
        assert!(
            matches!(code, WarningCode::InvalidValue | WarningCode::UnknownClass),
            "{class}: {code:?}"
        );
    }
}
