//! CSS Color 4 parsing, conversion to sRGB and gamut mapping.

use super::{app_system, hex, style, system};
use crate::style::color::{Color, Rgba, delta_e_ok, oklch_clipped, parse_color, to_oklch};
use crate::style::theme::Theme;
use crate::style::units::UnitContext;

fn rgba(text: &str) -> Rgba {
    match parse_color(text) {
        Ok(Color::Rgba(rgba)) => rgba,
        other => panic!("`{text}`: {other:?}"),
    }
}

fn assert_rgba(text: &str, expected: [f32; 4]) {
    let actual = rgba(text);
    let channels = [actual.r, actual.g, actual.b, actual.a];
    for (channel, (left, right)) in channels.iter().zip(expected).enumerate() {
        assert!(
            (left - right).abs() < 2e-3,
            "`{text}` channel {channel}: {channels:?}, expected {expected:?}"
        );
    }
}

#[test]
fn css_color_syntax() {
    assert_rgba("#336699", [0.2, 0.4, 0.6, 1.0]);
    assert_rgba("#369", [0.2, 0.4, 0.6, 1.0]);
    assert_rgba("#33669980", [0.2, 0.4, 0.6, 128.0 / 255.0]);
    assert_rgba("rgb(255 0 0 / 50%)", [1.0, 0.0, 0.0, 0.5]);
    assert_rgba("rgba(0, 0, 255, 0.25)", [0.0, 0.0, 1.0, 0.25]);
    assert_rgba("rgb(100% 50% 0%)", [1.0, 0.5, 0.0, 1.0]);
    assert_rgba("hsl(120 100% 25%)", [0.0, 0.5, 0.0, 1.0]);
    assert_rgba("HSL(0.5TURN, 100%, 50%)", [0.0, 1.0, 1.0, 1.0]);
    assert_rgba("transparent", [0.0, 0.0, 0.0, 0.0]);
    assert_rgba("navy", [0.0, 0.0, 128.0 / 255.0, 1.0]);
    assert_eq!(rgba(" RebeccaPurple "), rgba("#663399"));
    assert_eq!(rgba("DarkSlateGray"), rgba("darkslategrey"));
    assert_eq!(rgba("PapayaWhip"), rgba("#ffefd5"));
    assert!(matches!(
        parse_color("currentColor"),
        Ok(Color::Current { alpha: 1.0 })
    ));
}

#[test]
fn oklab_and_oklch_match_reference_values() {
    // sRGB primaries in OKLab from Björn Ottosson's reference implementation.
    assert_rgba("oklab(0.627955 0.224863 0.125846)", [1.0, 0.0, 0.0, 1.0]);
    assert_rgba("oklab(0.866440 -0.233888 0.179498)", [0.0, 1.0, 0.0, 1.0]);
    assert_rgba("oklab(0.452014 -0.032457 -0.311528)", [0.0, 0.0, 1.0, 1.0]);
    assert_rgba("oklch(100% 0 0)", [1.0, 1.0, 1.0, 1.0]);
    assert_rgba("oklch(0% 0 0)", [0.0, 0.0, 0.0, 1.0]);
    // Polar form of the red primary, hue in degrees and in other angle units.
    assert_rgba("oklch(0.627955 0.257683 29.2339)", [1.0, 0.0, 0.0, 1.0]);
    assert_rgba("oklch(62.7955% 0.257683 0.51023rad)", [1.0, 0.0, 0.0, 1.0]);
    assert_rgba(
        "oklch(62.7955% 0.257683 29.2339 / 0.4)",
        [1.0, 0.0, 0.0, 0.4],
    );
}

#[test]
fn color_mix_interpolates_with_premultiplied_alpha() {
    assert_rgba("color-mix(in srgb, #ff0000, #0000ff)", [0.5, 0.0, 0.5, 1.0]);
    assert_rgba(
        "color-mix(in srgb, #ff0000 25%, #0000ff)",
        [0.25, 0.0, 0.75, 1.0],
    );
    assert_eq!(
        rgba("COLOR-MIX(in SRGB, rebeccapurple, papayawhip)"),
        rgba("color-mix(in srgb, #663399, #ffefd5)")
    );
    // Tailwind's opacity modifier: mixing with transparent keeps the hue.
    assert_rgba(
        "color-mix(in oklab, #336699 50%, transparent)",
        [0.2, 0.4, 0.6, 0.5],
    );
    assert_rgba(
        "color-mix(in oklch, oklch(60% 0.1 10), oklch(60% 0.1 50))",
        rgba_channels(rgba("oklch(60% 0.1 30)")),
    );
}

fn rgba_channels(rgba: Rgba) -> [f32; 4] {
    [rgba.r, rgba.g, rgba.b, rgba.a]
}

#[test]
fn color_mix_takes_missing_components_from_the_other_color() {
    // CSS Color 4 §12.4: a `none` component takes the other color's value.
    assert_rgba(
        "color-mix(in oklch, oklch(0.7 0.15 none), oklch(0.7 0.15 240))",
        rgba_channels(rgba("oklch(0.7 0.15 240)")),
    );
    assert_rgba(
        "color-mix(in srgb, rgb(255 0 0 / none), blue)",
        [0.5, 0.0, 0.5, 1.0],
    );
    assert_rgba(
        "color-mix(in srgb, rgb(none 0 0), rgb(255 0 255))",
        [1.0, 0.0, 0.5, 1.0],
    );
    // A hue is analogous between `hsl()` and OKLCH, so it carries over;
    // `hsl(0 100% 50%)` is the red primary.
    assert_rgba(
        "color-mix(in oklch, hsl(none 100% 50%), oklch(0.7 0.15 240))",
        rgba_channels(rgba(
            "color-mix(in oklch, oklch(0.627955 0.257683 240), oklch(0.7 0.15 240))",
        )),
    );
    // Outside a mix, and when both colors miss it, `none` is zero.
    assert_eq!(rgba("oklch(0.7 0.15 none)"), rgba("oklch(0.7 0.15 0)"));
    assert_rgba("rgb(255 0 0 / none)", [1.0, 0.0, 0.0, 0.0]);
    assert_rgba(
        "color-mix(in srgb, rgb(none 0 0), rgb(none 0 255))",
        [0.0, 0.0, 0.5, 1.0],
    );
}

#[test]
fn unsupported_and_invalid_colors_are_errors() {
    for text in [
        "#12345",
        "rgb(1 2)",
        "oklch(50% 0.1)",
        "notacolor",
        "lab(50% 20 30)",
        "url(x.png)",
        "color-mix(in hsl, red, blue)",
    ] {
        assert!(parse_color(text).is_err(), "{text}");
    }
}

#[test]
fn out_of_gamut_colors_are_mapped_with_css_color_4() {
    // Far outside sRGB: chroma reduction keeps lightness and hue, clipping
    // would shift them.
    let mapped = rgba("oklch(70% 0.35 145)");
    for channel in [mapped.r, mapped.g, mapped.b] {
        assert!((0.0..=1.0).contains(&channel));
    }
    let clipped = oklch_clipped(0.7, 0.35, 145.0);
    assert!(
        delta_e_ok(mapped, clipped) > 0.01,
        "mapping differs from clipping"
    );
    let [lightness, chroma, hue] = to_oklch(mapped);
    assert!(
        (lightness - 0.7).abs() < 0.02,
        "lightness kept: {lightness}"
    );
    assert!((hue - 145.0).abs() < 3.0, "hue kept: {hue}");
    assert!(chroma < 0.35, "chroma reduced: {chroma}");
    let [clipped_lightness, ..] = to_oklch(clipped);
    assert!((clipped_lightness - 0.7).abs() > (lightness - 0.7).abs());
}

#[test]
fn tailwind_palette_converts_to_srgb() {
    let (theme, problems) = Theme::from_sources(UnitContext::default(), &[]);
    assert!(problems.is_empty(), "{problems:?}");
    // 26 hues × 11 shades + black and white, plus `paper` and `ink`.
    assert_eq!(theme.color_count(), 288 + 2);
    let system = system();
    assert_eq!(hex(style(&system, "bg-white").background_color), "#ffffff");
    assert_eq!(hex(style(&system, "bg-black").background_color), "#000000");
    assert_eq!(hex(style(&system, "bg-paper").background_color), "#ffffff");
    assert_eq!(hex(style(&system, "text-ink").color), "#111827");
    // The neutral grays are inside sRGB, so no mapping applies.
    let gray = rgba("oklch(98.5% 0 0)");
    assert!((gray.r - gray.b).abs() < 1e-6 && gray.r > 0.97);
}

#[test]
fn opacity_modifiers_scale_alpha() {
    let system = app_system();
    for (classes, alpha) in [
        ("bg-brand/50", 0.5),
        ("bg-brand/[0.35]", 0.35),
        ("bg-brand/[35%]", 0.35),
        ("text-[#0f766e]/25", 0.25),
    ] {
        let style = style(&system, classes);
        let color = style.background_color.or(style.color);
        let Some(Color::Rgba(rgba)) = color else {
            panic!("{classes}: {color:?}");
        };
        assert!((rgba.a - alpha).abs() < 1e-6, "{classes}: {rgba:?}");
    }
    assert!(matches!(
        style(&system, "bg-current/50").background_color,
        Some(Color::Current { alpha }) if (alpha - 0.5).abs() < 1e-6
    ));
}
