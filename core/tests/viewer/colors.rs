//! Color spaces, the functions they and shadings use, and images in them, compared with
//! hayro's rasterization of the same pages.

use crate::paint::{binary, compare, page, render, stream};

const SPOT: &str = "<< /FunctionType 2 /Domain [0 1] /C0 [0 0 0 0] /C1 [0.1 0.8 0.9 0.1] /N 1.5 >>";
const CALIBRATED_RGB: &str = "[/CalRGB << /WhitePoint [0.9505 1 1.089] /BlackPoint [0.02 0.02 0.02] /Gamma [2.2 1.8 2] /Matrix [0.41 0.21 0.02 0.36 0.72 0.12 0.18 0.07 0.95] >>]";
const CALIBRATED_GRAY: &str = "[/CalGray << /WhitePoint [0.95 1 1.09] /Gamma 2.2 >>]";
const LAB: &str = "[/Lab << /WhitePoint [0.96 1 0.82] /Range [-90 90 -80 80] >>]";

/// A color space with its number of components and the objects it refers to from 5 on.
struct Space {
    name: &'static str,
    definition: String,
    components: usize,
    objects: Vec<String>,
}

impl Space {
    fn is_palette(&self) -> bool {
        self.definition.starts_with("[/Indexed")
    }

    /// The largest difference that counts as equal. Both renderers manage the colors of Lab
    /// themselves and clip those outside of sRGB in their own way.
    fn tolerance(&self) -> u8 {
        let is_lab = self.definition == LAB || self.objects.iter().any(|it| it.contains(LAB));
        if is_lab { 24 } else { 2 }
    }
}

fn space(name: &'static str, components: usize, definition: &str, objects: Vec<String>) -> Space {
    Space {
        name,
        definition: definition.to_owned(),
        components,
        objects,
    }
}

fn calculator(inputs: usize, outputs: usize, program: &str) -> String {
    stream(
        &format!(
            "/FunctionType 4 /Domain [{}] /Range [{}]",
            "0 1 ".repeat(inputs),
            "0 1 ".repeat(outputs)
        ),
        program,
    )
}

/// A sampled function of three inputs and three outputs with two samples per input.
fn sampled(bits: u8, extra: &str) -> String {
    let samples: Vec<u8> = (0..24 * usize::from(bits) / 8)
        .map(|index| (index * 83 % 256) as u8)
        .collect();
    binary(
        &format!(
            "/FunctionType 0 /Domain [0 1 0 1 0 1] /Range [0 1 0 1 0 1] /Size [2 2 2] /BitsPerSample {bits} {extra}"
        ),
        &samples,
    )
}

fn spaces() -> Vec<Space> {
    let nine = format!("{{ {} add 2 div }}", "pop ".repeat(7));
    vec![
        space("calibrated RGB", 3, CALIBRATED_RGB, vec![]),
        space(
            "RGB with defaults",
            3,
            "[/CalRGB << /WhitePoint [1 1 1] >>]",
            vec![],
        ),
        space("calibrated gray", 1, CALIBRATED_GRAY, vec![]),
        space("calibrated CMYK", 4, "[/CalCMYK << >>]", vec![]),
        space("Lab", 3, LAB, vec![]),
        space("names in arrays", 3, "[/DeviceRGB]", vec![]),
        space("a gray name in an array", 1, "[/DeviceGray]", vec![]),
        space("a CMYK name in an array", 4, "[/DeviceCMYK]", vec![]),
        space(
            "a spot color",
            1,
            &format!("[/Separation /Spot /DeviceCMYK {SPOT}]"),
            vec![],
        ),
        space(
            "all colorants",
            1,
            "[/Separation /All /DeviceGray 5 0 R]",
            vec![calculator(1, 1, "{ 1 exch sub }")],
        ),
        space(
            "no colorant",
            1,
            &format!("[/Separation /None /DeviceCMYK {SPOT}]"),
            vec![],
        ),
        space(
            "one of N colorants",
            1,
            &format!("[/DeviceN [/Orange] /DeviceCMYK {SPOT}]"),
            vec![],
        ),
        space(
            "two colorants",
            2,
            "[/DeviceN [/A /B] /DeviceRGB 5 0 R]",
            vec![calculator(2, 3, "{ 2 copy mul 3 1 roll }")],
        ),
        space(
            "three sampled colorants",
            3,
            "[/DeviceN [/A /B /C] /DeviceRGB 5 0 R]",
            vec![sampled(8, "")],
        ),
        space(
            "colorants sampled in 16 bits",
            3,
            "[/DeviceN [/A /B /C] /DeviceRGB 5 0 R]",
            vec![sampled(
                16,
                "/Encode [1 0 0 1 0.2 0.9] /Decode [1 0 0 0.5 0 1]",
            )],
        ),
        space(
            "colorants sampled in 4 bits for Lab",
            3,
            &format!("[/DeviceN [/A /B /C] {CALIBRATED_RGB} 5 0 R]"),
            vec![sampled(4, "")],
        ),
        space(
            "nine colorants",
            9,
            "[/DeviceN [/A /B /C /D /E /F /G /H /I] /DeviceGray 5 0 R]",
            vec![calculator(9, 1, &nine)],
        ),
        space(
            "no colorants",
            2,
            "[/DeviceN [/None /None] /DeviceRGB 5 0 R]",
            vec![calculator(2, 3, "{ 0 }")],
        ),
        space(
            "a palette",
            1,
            "[/Indexed /DeviceRGB 3 <FF000000C00010 20FFEEDD00>]",
            vec![],
        ),
        space(
            "a palette of grays",
            1,
            "[/Indexed /DeviceGray 3 <0050A0FF>]",
            vec![],
        ),
        space(
            "a calibrated palette from a stream",
            1,
            &format!("[/Indexed {CALIBRATED_RGB} 3 5 0 R]"),
            vec![binary(
                "",
                &[250, 10, 30, 10, 240, 60, 90, 90, 250, 128, 128, 10],
            )],
        ),
        space(
            "a broken RGB profile",
            3,
            "[/ICCBased 5 0 R]",
            vec![stream("/N 3", "not a profile")],
        ),
        space(
            "a broken gray profile",
            1,
            "[/ICCBased 5 0 R]",
            vec![stream("/N 1", "not a profile")],
        ),
        space(
            "a broken CMYK profile",
            4,
            "[/ICCBased 5 0 R]",
            vec![stream("/N 4", "not a profile")],
        ),
        space(
            "a broken profile with an alternate",
            3,
            "[/ICCBased 5 0 R]",
            vec![stream(&format!("/N 3 /Alternate {LAB}"), "not a profile")],
        ),
        space("an unknown space", 3, "[/Unknown /DeviceRGB]", vec![]),
    ]
}

/// Component values that differ per cell of a 4 × 4 grid, from 0 to 1.
fn values(space: &Space, cell: usize) -> Vec<f64> {
    let indexed = space.is_palette();
    (0..space.components)
        .map(|component| {
            let value = ((cell * 5 + component * 7) % 16) as f64 / 15.0;
            match (space.definition == LAB, component) {
                _ if indexed => (cell % 5) as f64,
                (true, 0) => value * 100.0,
                (true, _) => value * 160.0 - 80.0,
                _ => value,
            }
        })
        .collect()
}

#[test]
fn fills_and_strokes_match_in_every_color_space() {
    let mut differences = Vec::new();
    for space in spaces() {
        let mut content = String::from("/S cs /S CS 4 w\n");
        for cell in 0..16 {
            let color: Vec<String> = values(&space, cell)
                .iter()
                .map(|value| format!("{value:.4}"))
                .collect();
            let color = color.join(" ");
            let (x, y) = (cell % 4 * 25 + 4, cell / 4 * 25 + 4);
            let (fill, stroke) = if cell % 2 == 0 {
                ("sc", "SC")
            } else {
                ("scn", "SCN")
            };
            content.push_str(&format!("{color} {fill} {x} {y} 8 16 re f\n"));
            content.push_str(
                &format!("{color} {stroke} {} {y} m 0 16 rlineto S\n", x + 14)
                    .replace("0 16 rlineto", &format!("{} {} l", x + 14, y + 16)),
            );
        }
        let objects: Vec<&str> = space.objects.iter().map(String::as_str).collect();
        let resources = format!("/ColorSpace << /S {} >>", space.definition);
        let pdf = page(&resources, &content, &objects);
        if space.name.starts_with("no colorant") {
            // Nothing is painted, which the comparison would take for a mistake.
            let frame = render(&pdf, 1.0);
            assert!(frame.rgba().iter().all(|value| *value == 255));
        } else {
            let result = compare(&pdf, 2.0, space.tolerance(), 1.5);
            differences.extend(result.err().map(|error| format!("{}: {error}", space.name)));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// An 8 × 8 image of noise with rows padded to bytes. The indices of palettes are small or,
/// for inverted ones, large.
fn samples(bits: usize, space: &Space) -> Vec<u8> {
    let row = (8 * bits * space.components).div_ceil(8);
    let palette = bits == 8 && space.is_palette();
    (0..row * 8)
        .map(|index| (index * 151 + 43) as u8)
        .map(|value| match value % 10 {
            _ if !palette => value,
            small @ 0..5 => small,
            large => 246 + large,
        })
        .collect()
}

#[test]
fn images_match_in_every_color_space_and_depth() {
    let mut differences = Vec::new();
    for space in spaces() {
        // An image of a space without colorants is drawn in its alternate space.
        if space.name == "an unknown space" || space.name.starts_with("no colorant") {
            continue;
        }
        for bits in [1, 2, 4, 8, 16] {
            let indexed = space.is_palette();
            if indexed && bits == 16 {
                continue;
            }
            let inverted = if space.definition == LAB {
                "/Decode [100 0 80 -80 -80 80]".to_owned()
            } else if indexed {
                format!("/Decode [{} 0]", (1 << bits) - 1)
            } else {
                format!("/Decode [{}]", "1 0 ".repeat(space.components))
            };
            for decode in ["", &inverted] {
                let image = binary(
                    &format!(
                        "/Type /XObject /Subtype /Image /Width 8 /Height 8 /BitsPerComponent {bits} /ColorSpace {} {decode}",
                        space.definition
                    ),
                    &samples(bits, &space),
                );
                let mut objects: Vec<&str> = space.objects.iter().map(String::as_str).collect();
                objects.push(&image);
                let resources = format!("/XObject << /I {} 0 R >>", objects.len() + 4);
                let pdf = page(&resources, "q 80 0 0 80 10 10 cm /I Do Q", &objects);
                let result = compare(&pdf, 2.0, space.tolerance(), 1.0);
                let what = format!("{}, {bits} bits, {decode}", space.name);
                differences.extend(result.err().map(|error| format!("{what}: {error}")));
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
