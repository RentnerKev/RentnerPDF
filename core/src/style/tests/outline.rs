//! `outline-*` classes, as Tailwind CSS reads them.

use super::{app_system, hex, issue, style, system};
use crate::style::decl::BorderStyle;
use crate::style::units::Length;
use crate::warning::WarningCode;

#[test]
fn widths_and_offsets() {
    let system = system();
    let px = |value: f32| Some(Length::pt(value * 0.75));
    for (class, width) in [
        ("outline", px(1.0)),
        ("outline-0", px(0.0)),
        ("outline-2", px(2.0)),
        ("outline-[3px]", px(3.0)),
        ("outline-[length:3px]", px(3.0)),
        ("outline-[0.5em]", Some(Length::em(0.5))),
        ("outline-2 outline", px(1.0)),
    ] {
        assert_eq!(style(&system, class).outline_width, width, "{class}");
    }
    for (class, offset) in [
        ("outline-offset-2", px(2.0)),
        ("-outline-offset-2", px(-2.0)),
        ("outline-offset-[1mm]", Some(Length::pt(72.0 / 25.4))),
        ("outline-offset-[-3px]", px(-3.0)),
        ("-outline-offset-[3px]", px(-3.0)),
        ("outline-offset-0", px(0.0)),
    ] {
        let style = style(&system, class);
        assert_eq!(style.outline_offset, offset, "{class}");
        assert_eq!(style.outline_width, None, "{class}");
    }
}

#[test]
fn colors_and_styles() {
    let system = app_system();
    let color = |class: &str| hex(style(&system, class).outline_color);
    assert_eq!(color("outline-brand"), "#0f766e");
    assert_eq!(color("outline-[#123456]"), "#123456");
    assert_eq!(color("outline-(--color-brand)"), "#0f766e");
    assert_eq!(style(&system, "outline-brand").outline_width, None);
    assert!(style(&system, "outline-brand/50").outline_color.is_some());
    assert!(style(&system, "outline-current").outline_color.is_some());
    for (class, line) in [
        ("outline-solid", BorderStyle::Solid),
        ("outline-dashed", BorderStyle::Dashed),
        ("outline-dotted", BorderStyle::Dotted),
        ("outline-double", BorderStyle::Double),
        ("outline-none", BorderStyle::None),
        ("outline-hidden", BorderStyle::None),
        ("outline-none outline-dashed", BorderStyle::Dashed),
    ] {
        assert_eq!(style(&system, class).outline_style, Some(line), "{class}");
    }
}

#[test]
fn values_tailwind_rejects_are_reported() {
    let system = system();
    for class in [
        "outline-1.5",
        "outline-px",
        "outline-2/50",
        "outline-[3]",
        "outline-[10%]",
        "outline-[-2px]",
        "outline-[length:3px]/50",
        "-outline-2",
        "outline-nocolor",
        "outline-offset",
        "outline-offset-2.5",
        "outline-offset-px",
        "outline-offset-[10%]",
        "outline-offset-2/50",
    ] {
        let code = issue(&system, class).code;
        assert!(
            matches!(code, WarningCode::UnknownClass | WarningCode::InvalidValue),
            "{class}: {code:?}"
        );
    }
    assert_eq!(
        issue(&system, "outline-inherit").code,
        WarningCode::UnsupportedClass
    );
}
