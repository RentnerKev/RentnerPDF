#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

use color::{Oklab, Srgb, parse_color as oracle_parse};
use rentnerpdf_spike_classname_tailwind::color::{ColorError, delta_e_ok};
use rentnerpdf_spike_classname_tailwind::{Color, GamutMapping, Rgba, parse_color};

const TAILWIND_THEME: &str = include_str!("../assets/tailwind-theme.css");

fn rgba(text: &str, mapping: GamutMapping) -> Rgba {
    match parse_color(text, mapping) {
        Ok(Color::Rgba(rgba)) => rgba,
        other => panic!("`{text}`: {other:?}"),
    }
}

/// The `color` crate (linebender, Apache-2.0 OR MIT) converts without gamut
/// mapping; clamping its result equals our `Clip` mode.
fn oracle(text: &str) -> [f32; 4] {
    let [r, g, b, a] = oracle_parse(text)
        .unwrap_or_else(|error| panic!("oracle cannot parse `{text}`: {error:?}"))
        .to_alpha_color::<Srgb>()
        .components;
    [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), a]
}

fn assert_matches_oracle(text: &str, actual: Rgba) {
    let expected = oracle(text);
    let actual = [actual.r, actual.g, actual.b, actual.a];
    for (channel, (left, right)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (left - right).abs() < 2e-3,
            "`{text}` channel {channel}: ours {actual:?}, oracle {expected:?}"
        );
    }
}

/// OKLab of a color as the oracle sees it (no gamut mapping).
fn oklab(text: &str) -> [f32; 3] {
    let [l, a, b, _] = oracle_parse(text)
        .unwrap()
        .to_alpha_color::<Oklab>()
        .components;
    [l, a, b]
}

fn distance(first: [f32; 3], second: [f32; 3]) -> f32 {
    first
        .iter()
        .zip(second)
        .map(|(left, right)| (left - right).powi(2))
        .sum::<f32>()
        .sqrt()
}

fn palette() -> Vec<(&'static str, &'static str)> {
    TAILWIND_THEME
        .lines()
        .filter_map(|line| line.trim().strip_prefix("--color-"))
        .filter_map(|declaration| declaration.split_once(':'))
        .map(|(name, value)| (name, value.trim().trim_end_matches(';')))
        .collect()
}

#[test]
fn tailwind_palette_matches_oracle_and_reports_gamut() {
    let palette = palette();
    assert_eq!(
        palette.len(),
        288,
        "Tailwind v4.3 ships 26 hues x 11 shades + black/white"
    );
    let mut out_of_gamut = 0;
    let mut mapped_differently = 0;
    let mut max_clip_error: (f32, &str) = (0.0, "");
    let mut max_difference: (f64, &str) = (0.0, "");
    for (name, value) in &palette {
        let raw = oracle_parse(value)
            .unwrap()
            .to_alpha_color::<Srgb>()
            .components;
        if raw[..3]
            .iter()
            .any(|channel| !(-1e-6..=1.0 + 1e-6).contains(channel))
        {
            out_of_gamut += 1;
        }
        let clipped = rgba(value, GamutMapping::Clip);
        assert_matches_oracle(value, clipped);
        let clip_error = distance(oklab(value), oklab(&clipped.to_hex()));
        if clip_error > max_clip_error.0 {
            max_clip_error = (clip_error, name);
        }
        let mapped = rgba(value, GamutMapping::Css4);
        if mapped != clipped {
            mapped_differently += 1;
            let difference = delta_e_ok(mapped, clipped);
            if difference > max_difference.0 {
                max_difference = (difference, name);
            }
        }
        for channel in [mapped.r, mapped.g, mapped.b] {
            assert!((0.0..=1.0).contains(&channel), "{name} not in gamut");
        }
    }
    println!(
        "palette: {} colors, {out_of_gamut} outside sRGB; max deltaEOK original vs clip {:.4} ({}); css4 differs from clip for {mapped_differently}, max deltaEOK {:.4} ({})",
        palette.len(),
        max_clip_error.0,
        max_clip_error.1,
        max_difference.0,
        max_difference.1
    );
    assert!(out_of_gamut > 0, "Tailwind v4 uses wide-gamut colors");
}

#[test]
fn css4_mapping_keeps_lightness_and_hue() {
    // Far outside sRGB: clipping shifts lightness, chroma reduction keeps it.
    let text = "oklch(70% 0.35 145)";
    let mapped = rgba(text, GamutMapping::Css4);
    let clipped = rgba(text, GamutMapping::Clip);
    assert_ne!(mapped, clipped);
    let lightness = |color: Rgba| oklab(&color.to_hex())[0];
    assert!((lightness(mapped) - 0.70).abs() < (lightness(clipped) - 0.70).abs());
    assert!((lightness(mapped) - 0.70).abs() < 0.02);
    assert_eq!(rgba("oklch(100% 0.3 120)", GamutMapping::Css4), Rgba::WHITE);
    assert_eq!(rgba("oklch(0% 0.3 120)", GamutMapping::Css4), Rgba::BLACK);
}

#[test]
fn syntax_forms_match_oracle() {
    for text in [
        "#0f766e",
        "#fff",
        "#0f766e80",
        "#f0f8",
        "rgb(15, 118, 110)",
        "rgba(15, 118, 110, 0.5)",
        "rgb(15 118 110 / 50%)",
        "rgb(100% 50% 0%)",
        "hsl(210, 40%, 50%)",
        "hsl(210deg 40% 50% / 0.25)",
        "hsl(0.5turn 100% 25%)",
        "oklch(0.7 0.1 200)",
        "oklch(70% 0.1 200 / 0.5)",
        "oklab(0.6 -0.1 0.05)",
        "oklab(60% -25% 12.5%)",
        "black",
        "white",
        "transparent",
        "orange",
    ] {
        assert_matches_oracle(text, rgba(text, GamutMapping::Css4));
    }
}

#[test]
fn none_components_and_current_color() {
    assert_eq!(
        rgba("oklch(0.5 none none)", GamutMapping::Css4),
        rgba("oklch(0.5 0 0)", GamutMapping::Css4)
    );
    assert_eq!(
        parse_color("currentColor", GamutMapping::Css4),
        Ok(Color::Current { alpha: 1.0 })
    );
}

#[test]
fn rejects_invalid_and_unsupported() {
    for text in [
        "#12",
        "#ggg",
        "rgb(1, 2)",
        "oklch(1 2)",
        "notacolor",
        "rgb(1 2 3 / 4 / 5)",
        "",
    ] {
        assert!(
            matches!(
                parse_color(text, GamutMapping::Css4),
                Err(ColorError::Invalid(_))
            ),
            "`{text}` should be invalid"
        );
    }
    for text in [
        "lab(50% 20 30)",
        "color(display-p3 1 0 0)",
        "url(x.png)",
        "var(--x)",
    ] {
        assert!(
            matches!(
                parse_color(text, GamutMapping::Css4),
                Err(ColorError::Unsupported(_))
            ),
            "`{text}` should be unsupported"
        );
    }
}

#[test]
fn color_mix() {
    let mixed = rgba("color-mix(in srgb, red, blue)", GamutMapping::Css4);
    assert_eq!(mixed.to_hex(), "#800080");
    // Tailwind's opacity modifier: same color, half alpha.
    let half = rgba(
        "color-mix(in oklab, #0f766e 50%, transparent)",
        GamutMapping::Css4,
    );
    assert_eq!(half.to_hex(), "#0f766e80");
    let half_oklch = rgba(
        "color-mix(in oklch, #0f766e 50%, transparent)",
        GamutMapping::Css4,
    );
    assert_eq!(half_oklch.to_hex(), "#0f766e80");
    // Percentages below 100 % reduce alpha (CSS Color 5).
    let partial = rgba("color-mix(in srgb, red 30%, blue 20%)", GamutMapping::Css4);
    assert!((partial.a - 0.5).abs() < 1e-6);
    assert_eq!(
        rgba("color-mix(in srgb, red 30%, blue 20%)", GamutMapping::Css4).to_hex(),
        "#99006680"
    );
    let linear = rgba(
        "color-mix(in srgb-linear, black, white)",
        GamutMapping::Css4,
    );
    assert_eq!(linear.to_hex(), "#bcbcbc");
    let nested = rgba(
        "color-mix(in oklab, color-mix(in srgb, red, blue) 50%, white)",
        GamutMapping::Css4,
    );
    assert!(nested.a > 0.99);
    assert!(matches!(
        parse_color("color-mix(in hsl, red, blue)", GamutMapping::Css4),
        Err(ColorError::Unsupported(_))
    ));
    assert!(matches!(
        parse_color("color-mix(in srgb, red 120%, blue)", GamutMapping::Css4),
        Err(ColorError::Invalid(_))
    ));
}
