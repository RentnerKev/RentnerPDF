//! `indent-*` classes, as Tailwind CSS reads them.

use super::{assert_close, issue, style, system};
use crate::warning::WarningCode;

#[test]
fn spacing_values_and_arbitrary_lengths() {
    let system = system();
    for (class, expected) in [
        ("indent-0", 0.0),
        ("indent-px", 0.75),
        ("indent-4", 12.0),
        ("indent-1.5", 4.5),
        ("-indent-4", -12.0),
        ("-indent-px", -0.75),
        ("indent-[10pt]", 10.0),
        ("indent-[-10pt]", -10.0),
        ("-indent-[10pt]", -10.0),
    ] {
        let indent = style(&system, class).text_indent.expect("an indent");
        assert_close(indent.pt, expected);
        assert_eq!((indent.em, indent.percent), (0.0, 0.0), "{class}");
    }
    let indent = style(&system, "-indent-[10%]").text_indent;
    assert_eq!(indent.map(|indent| indent.percent), Some(-10.0));
    let indent = style(&system, "indent-4 indent-[2em]").text_indent;
    assert_eq!(
        indent.map(|indent| (indent.pt, indent.em)),
        Some((0.0, 2.0))
    );
}

#[test]
fn values_tailwind_rejects_are_reported() {
    let system = system();
    for class in [
        "indent",
        "indent-full",
        "indent-auto",
        "indent-1/2",
        "indent-1.3",
        "indent-[red]",
        "--indent-4",
    ] {
        let code = issue(&system, class).code;
        assert!(
            matches!(code, WarningCode::InvalidValue | WarningCode::UnknownClass),
            "{class}: {code:?}"
        );
    }
}
