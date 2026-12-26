//! Classes that align the items and the content of a container.

use super::{issue, style, system};
use crate::style::align::{Align, Alignment, Distribute};
use crate::warning::WarningCode;

#[test]
fn place_classes_set_both_axes() {
    let system = system();
    let items = style(&system, "place-items-end-safe");
    let at = Some(Align::At(Alignment::SafeBoxEnd));
    assert_eq!((items.align_items, items.justify_items), (at, at));
    let own = style(&system, "place-self-stretch justify-self-end");
    assert_eq!(own.align_self, Some(Align::Stretch));
    assert_eq!(own.justify_self, Some(Align::At(Alignment::End)));
    let content = style(&system, "place-content-between content-center-safe");
    assert_eq!(content.justify_content, Some(Distribute::SpaceBetween));
    assert_eq!(
        content.align_content,
        Some(Distribute::At(Alignment::SafeCenter))
    );
    let baseline = style(&system, "place-items-baseline");
    assert_eq!(baseline.align_items, Some(Align::Baseline));
}

#[test]
fn values_without_support_say_what_to_use() {
    let system = system();
    for (class, instead) in [
        ("items-baseline-last", "items-baseline"),
        ("self-baseline-last", "self-baseline"),
        ("justify-baseline", "justify-start"),
        ("content-baseline", "content-start"),
        ("place-content-baseline", "place-content-start"),
        ("collapse", "invisible"),
    ] {
        let issue = issue(&system, class);
        assert_eq!(issue.code, WarningCode::UnsupportedClass, "{class}");
        assert!(issue.message.contains(instead), "{class}");
    }
    for class in ["justify-items-baseline", "place-self-baseline"] {
        let code = issue(&system, class).code;
        assert_eq!(code, WarningCode::UnknownClass, "{class}");
    }
}

#[test]
fn positions_measure_from_the_start_of_the_container() {
    use Alignment::{BoxEnd, BoxStart, Center, End, SafeBoxEnd, SafeCenter, SafeEnd, Start};
    // Alignment, and its offsets with 10 left and with 10 lacking: in a
    // container that runs along its box, and in one that is reversed.
    for (alignment, along, reversed) in [
        (Start, [0.0, 0.0], [0.0, 0.0]),
        (End, [10.0, -10.0], [10.0, -10.0]),
        (Center, [5.0, -5.0], [5.0, -5.0]),
        (BoxStart, [0.0, 0.0], [10.0, -10.0]),
        (BoxEnd, [10.0, -10.0], [0.0, 0.0]),
        (SafeCenter, [5.0, 0.0], [5.0, -10.0]),
        (SafeEnd, [10.0, 0.0], [10.0, -10.0]),
        (SafeBoxEnd, [10.0, 0.0], [0.0, -10.0]),
    ] {
        let offsets = |reversed| [10.0, -10.0].map(|free| alignment.offset(free, reversed));
        assert_eq!(offsets(false), along, "{alignment:?}");
        assert_eq!(offsets(true), reversed, "{alignment:?} reversed");
    }
}
