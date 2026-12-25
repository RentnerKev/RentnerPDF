//! Gradient utilities: Tailwind CSS v4 semantics of `bg-linear-*`,
//! `bg-radial-*`, `bg-conic-*`, `from-*`, `via-*` and `to-*`.

use super::{app_system, issue, issues, style, system};
use crate::style::Rgba;
use crate::style::gradient::{
    Gradient, GradientImage, GradientShape, LinearDirection, MAX_GRADIENT_STOPS, RadialExtent,
    RadialSize,
};
use crate::style::units::Length;
use crate::warning::WarningCode;

const CENTER: [Length; 2] = [Length::percent(50.0), Length::percent(50.0)];
const COVER: RadialSize = RadialSize::Extent {
    circle: false,
    extent: RadialExtent::FarthestCorner,
};

fn image(classes: &str) -> GradientImage {
    let gradient = style(&system(), classes).gradient;
    let image = gradient.and_then(|gradient| gradient.image);
    GradientImage::clone(&image.unwrap_or_else(|| panic!("`{classes}` sets no gradient")))
}

fn shape(classes: &str) -> GradientShape {
    image(classes).shape
}

/// The gradient a box with black 10 pt text draws.
fn resolved(classes: &str) -> Option<Gradient> {
    style(&app_system(), classes)
        .gradient?
        .resolve(Rgba::BLACK, 10.0)
}

/// Positions and colors at the stops of a gradient.
fn stops(classes: &str) -> Vec<(Option<Length>, String)> {
    let gradient = resolved(classes).unwrap_or_else(|| panic!("`{classes}` draws no gradient"));
    let first = gradient.ramps.first().and_then(|ramp| ramp.first());
    let ends = gradient.ramps.iter().filter_map(|ramp| ramp.last());
    let colors = first
        .into_iter()
        .chain(ends)
        .map(|stop| stop.color.to_hex());
    gradient.positions.iter().copied().zip(colors).collect()
}

/// The color in the middle between the first two stops.
fn middle(classes: &str) -> String {
    let gradient = resolved(classes).unwrap_or_else(|| panic!("`{classes}` draws no gradient"));
    let ramp = gradient.ramps.first().expect("a ramp");
    let next = ramp.iter().position(|stop| stop.at >= 0.5).expect("an end");
    let (from, to) = (ramp[next - 1], ramp[next]);
    crate::style::lerp(from.color, to.color, (0.5 - from.at) / (to.at - from.at)).to_hex()
}

fn percent(value: f32) -> Option<Length> {
    Some(Length::percent(value))
}

fn towards(x: i8, y: i8) -> GradientShape {
    GradientShape::Linear(LinearDirection::Towards { x, y })
}

fn angle(degrees: f32) -> GradientShape {
    GradientShape::Linear(LinearDirection::Angle(degrees))
}

#[test]
fn directions_and_their_aliases() {
    for (name, x, y) in [
        ("t", 0, -1),
        ("tr", 1, -1),
        ("r", 1, 0),
        ("br", 1, 1),
        ("b", 0, 1),
        ("bl", -1, 1),
        ("l", -1, 0),
        ("tl", -1, -1),
    ] {
        assert_eq!(shape(&format!("bg-linear-to-{name}")), towards(x, y));
        assert_eq!(
            image(&format!("bg-gradient-to-{name}")),
            image(&format!("bg-linear-to-{name}"))
        );
    }
    assert_eq!(shape("bg-linear-45"), angle(45.0));
    assert_eq!(shape("-bg-linear-45"), angle(-45.0));
    assert_eq!(shape("bg-linear-[25deg]"), angle(25.0));
    assert_eq!(shape("-bg-linear-[25deg]"), angle(-25.0));
    assert_eq!(shape("bg-linear-[0.25turn]"), angle(90.0));
    assert_eq!(shape("bg-linear-[to_left_top]"), towards(-1, -1));
    assert_eq!(shape("bg-linear-[red,blue]"), angle(180.0));
}

#[test]
fn radial_and_conic_shapes() {
    let radial = |size, center| GradientShape::Radial { size, center };
    let extent = |circle, extent| RadialSize::Extent { circle, extent };
    let at = |x, y| [Length::percent(x), Length::percent(y)];
    for (class, expected) in [
        ("bg-radial", radial(COVER, CENTER)),
        ("bg-radial-[at_top]", radial(COVER, at(50.0, 0.0))),
        ("bg-radial-[at_25%]", radial(COVER, at(25.0, 50.0))),
        ("bg-radial-[at_top_left]", radial(COVER, at(0.0, 0.0))),
        ("bg-radial-[at_50%_75%]", radial(COVER, at(50.0, 75.0))),
        (
            "bg-radial-[at_right_10pt_bottom_20%]",
            radial(
                COVER,
                [
                    Length::percent(100.0) + Length::pt(-10.0),
                    Length::percent(80.0),
                ],
            ),
        ),
        (
            "bg-radial-[circle_at_25%_30%,red,blue]",
            radial(extent(true, RadialExtent::FarthestCorner), at(25.0, 30.0)),
        ),
        (
            "bg-radial-[closest-side_circle]",
            radial(extent(true, RadialExtent::ClosestSide), CENTER),
        ),
        (
            "bg-radial-[30pt]",
            radial(RadialSize::Circle(Length::pt(30.0)), CENTER),
        ),
        (
            "bg-radial-[30pt_50%_at_left]",
            radial(
                RadialSize::Ellipse([Length::pt(30.0), Length::percent(50.0)]),
                at(0.0, 50.0),
            ),
        ),
    ] {
        assert_eq!(shape(class), expected, "{class}");
    }
    let conic = |from, center| GradientShape::Conic { from, center };
    for (class, expected) in [
        ("bg-conic", conic(0.0, CENTER)),
        ("bg-conic-90", conic(90.0, CENTER)),
        ("-bg-conic-90", conic(-90.0, CENTER)),
        ("bg-conic-[from_45deg]", conic(45.0, CENTER)),
        (
            "bg-conic-[from_45deg_at_25%_30%]",
            conic(45.0, at(25.0, 30.0)),
        ),
        ("bg-conic-[at_top]", conic(0.0, at(50.0, 0.0))),
    ] {
        assert_eq!(shape(class), expected, "{class}");
    }
}

#[test]
fn stops_take_their_defaults_from_tailwind() {
    assert_eq!(
        stops("bg-linear-to-r from-black to-white"),
        [
            (percent(0.0), "#000000".to_owned()),
            (percent(100.0), "#ffffff".to_owned())
        ]
    );
    assert_eq!(
        stops("bg-linear-to-r from-black from-10% via-brand via-[25mm] to-white to-90%"),
        [
            (percent(10.0), "#000000".to_owned()),
            (Some(Length::pt(25.0 * 72.0 / 25.4)), "#0f766e".to_owned()),
            (percent(90.0), "#ffffff".to_owned())
        ]
    );
    // A missing end is transparent and keeps the color of the other end.
    assert_eq!(
        stops("bg-linear-to-r to-brand"),
        [
            (percent(0.0), "#0f766e00".to_owned()),
            (percent(100.0), "#0f766e".to_owned())
        ]
    );
    assert_eq!(
        stops("bg-linear-to-r from-current/50 to-[1em] to-white"),
        [
            (percent(0.0), "#00000080".to_owned()),
            (Some(Length::pt(10.0)), "#ffffff".to_owned())
        ]
    );
    // Tailwind's stops follow those of an arbitrary value. The transparent
    // one has the color of the ramp that ends there.
    assert_eq!(
        stops("bg-linear-[90deg,red,lime_20%_30%] to-blue-500 to-[blue]"),
        [
            (None, "#ff0000".to_owned()),
            (percent(20.0), "#00ff00".to_owned()),
            (percent(30.0), "#00ff00".to_owned()),
            (percent(0.0), "#00ff0000".to_owned()),
            (percent(100.0), "#0000ff".to_owned())
        ]
    );
    assert_eq!(
        stops("bg-conic-[red_90deg,blue_0.5turn,lime_75%]"),
        [
            (percent(25.0), "#ff0000".to_owned()),
            (percent(50.0), "#0000ff".to_owned()),
            (percent(75.0), "#00ff00".to_owned())
        ]
    );
}

#[test]
fn incomplete_gradients_paint_nothing() {
    for classes in [
        "bg-linear-to-r",
        "bg-linear-to-r from-10%",
        "bg-linear-to-r via-none",
        "bg-linear-to-r via-black via-none",
        "from-black to-white",
        "bg-linear-to-r bg-none from-black to-white",
        "bg-linear-to-r from-transparent to-transparent",
        "bg-linear-[red]",
        // A length has no place on a circle.
        "bg-conic from-black to-white to-[10mm]",
    ] {
        assert_eq!(resolved(classes), None, "{classes}");
    }
    assert!(resolved("bg-linear-to-r via-black").is_some());
    assert!(resolved("bg-none bg-linear-to-r from-black").is_some());
}

#[test]
fn the_last_class_of_a_property_wins() {
    assert_eq!(
        stops("bg-linear-to-r from-white from-20% via-white from-black from-5% via-none to-white"),
        stops("bg-linear-to-r from-black from-5% to-white")
    );
    assert_eq!(
        image("bg-radial bg-linear-to-r/oklch bg-linear-to-l"),
        image("bg-linear-to-l")
    );
}

#[test]
fn colors_mix_in_the_requested_space() {
    // Reference values: Chromium 159, the middle of a 1001 px wide box. Only
    // Firefox follows CSS in OKLCH where a color such as white has no hue.
    for (classes, expected) in [
        ("bg-linear-to-r from-[red] to-[blue]", "#8c53a2"),
        ("bg-linear-to-r/srgb from-[red] to-[blue]", "#7f007f"),
        ("bg-linear-to-r/srgb-linear from-[red] to-[blue]", "#bb00bb"),
        ("bg-linear-to-r/hsl from-[red] to-[blue]", "#ff00ff"),
        (
            "bg-linear-to-r/[in_hsl_longer_hue] from-[red] to-[blue]",
            "#00ff00",
        ),
        ("bg-linear-to-r/oklch from-[red] to-[blue]", "#ba00c2"),
        ("bg-linear-to-r/longer from-[red] to-[blue]", "#009300"),
        ("bg-linear-to-r/increasing from-[red] to-[blue]", "#009300"),
        ("bg-linear-to-r/decreasing from-[red] to-[blue]", "#ba00c2"),
        // Without a color space, CSS mixes colors of the old syntax in sRGB.
        ("bg-linear-[90deg,red,blue]", "#7f007f"),
        ("bg-linear-[90deg] from-[red] to-[rgb(0,0,255)]", "#7f007f"),
        ("bg-linear-[90deg,red,oklch(45.2%_0.313_264.05)]", "#8c53a2"),
        ("bg-linear-[90deg_in_oklab,red,blue]", "#8c53a2"),
        // Colors outside of sRGB mix before they are fitted into it.
        ("bg-linear-to-r from-emerald-400 to-yellow-400", "#a9d15a"),
        ("bg-linear-to-r/oklch from-[#fff] to-blue-600", "#8bb4ff"),
        ("bg-linear-to-r/srgb from-emerald-400 to-red-500", "#648064"),
        // Fading to transparent keeps the color.
        ("bg-linear-to-r from-[red] to-transparent", "#ff00007f"),
        (
            "bg-linear-to-r/oklch from-transparent to-[blue]",
            "#0000fd80",
        ),
    ] {
        let actual = middle(classes);
        let channels = |hex: &str| {
            let mut value = u32::from_str_radix(&hex[1..], 16).expect("hex");
            if hex.len() == 7 {
                value = value << 8 | 0xff;
            }
            value.to_be_bytes()
        };
        let difference = channels(&actual)
            .into_iter()
            .zip(channels(expected))
            .map(|(actual, expected)| actual.abs_diff(expected))
            .max();
        assert!(difference <= Some(2), "{classes}: {actual}, not {expected}");
    }
}

#[test]
fn ramps_are_bounded() {
    let ramps = |classes: &str| -> usize {
        let gradient = resolved(classes).expect("a gradient");
        gradient.ramps.iter().map(|ramp| ramp.len() - 1).sum()
    };
    assert_eq!(ramps("bg-linear-to-r/srgb from-[red] to-[blue]"), 1);
    let ordinary = ramps("bg-linear-to-r from-sky-500 to-indigo-600");
    assert!((2..=16).contains(&ordinary), "{ordinary}");
    let rainbow = ["red", "lime", "blue"].repeat(16).join(",");
    let many = ramps(&format!("bg-linear-[90deg_in_oklch_longer_hue,{rainbow}]"));
    assert!((MAX_GRADIENT_STOPS - 1..=90).contains(&many), "{many}");
}

#[test]
fn wrong_values_are_reported() {
    let system = system();
    for class in [
        "bg-linear",
        "bg-linear-1.5",
        "bg-linear-to-x",
        "-bg-linear-to-r",
        "-bg-linear-[to_right]",
        "bg-linear-[to_right]/oklch",
        "bg-linear-[to_right_left]",
        "bg-linear-[25]",
        "bg-linear-[90deg,red_10px_20px_30px,blue]",
        "bg-linear-[90deg,red,]",
        "bg-linear-to-r/foo",
        "bg-linear-to-r/[oklch]",
        "bg-linear-to-r/[in_oklab_longer_hue]",
        "bg-gradient-45",
        "bg-gradient-to-r/oklch",
        "bg-radial-45",
        "bg-radial/50",
        "bg-radial-[square]",
        "bg-radial-[circle_50%]",
        "bg-radial-[at_top_top]",
        "bg-conic-[45deg]",
        "bg-conic-[red_10mm,blue]",
        "from-5",
        "from-12.5%",
        "from-10%/50",
        "from-none",
        "from-[45deg]",
        "to-(position:--x)",
    ] {
        let issue = issue(&system, class);
        assert_eq!(issue.code, WarningCode::InvalidValue, "{class}: {issue:?}");
    }
    for (class, message) in [
        (
            "bg-linear-to-r/lab",
            "gradients in lab are not supported; use oklab, oklch, hsl, srgb or srgb-linear",
        ),
        (
            "bg-linear-[red,30%,blue]",
            "color hints between gradient stops are not supported",
        ),
        (
            "bg-linear-[lab(50%_40_30),blue]",
            "lab() is not supported in PDF colors",
        ),
    ] {
        let issue = issue(&system, class);
        assert_eq!(
            (issue.code, issue.message.as_str()),
            (WarningCode::UnsupportedClass, message),
            "{class}"
        );
    }
    let stops = "red,".repeat(MAX_GRADIENT_STOPS);
    assert_eq!(
        issue(&system, &format!("bg-linear-[{stops}blue]")).code,
        WarningCode::UnsupportedClass
    );
    let misspelled = issues(&system, "from-redd-500 bg-linaer-to-r");
    let suggestions: Vec<_> = misspelled
        .iter()
        .map(|issue| issue.suggestion.as_deref())
        .collect();
    assert_eq!(suggestions, [Some("from-red-500"), Some("bg-linear-to-r")]);
}
