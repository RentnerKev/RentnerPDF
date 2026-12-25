use super::{Axis, AxisValue, Capabilities, ITALIC, SLANT, Variation};
use crate::text::style::{FontStyle, ParagraphStyle};

fn axis(tag: [u8; 4], min: f32, default: f32, max: f32) -> Axis {
    Axis {
        tag,
        min,
        default,
        max,
    }
}

#[test]
fn upright_text_resets_a_slanted_default_instance() {
    let style = ParagraphStyle::default();
    for (axis, slant) in [
        (axis(SLANT, -12.0, -12.0, 0.0), FontStyle::Normal),
        (axis(ITALIC, 0.0, 1.0, 1.0), FontStyle::Normal),
        // Italic text on a face matching chose as upright.
        (axis(SLANT, -12.0, -12.0, 0.0), FontStyle::Oblique),
    ] {
        let style = ParagraphStyle {
            font_style: slant,
            ..style.clone()
        };
        let variation = Variation::for_style(&[axis], &style, FontStyle::Normal);
        assert_eq!(
            variation.values(),
            [AxisValue {
                tag: axis.tag,
                value: 0.0
            }],
            "{axis:?}"
        );
    }
    // An upright default instance stays the font itself.
    let upright = axis(SLANT, -12.0, 0.0, 0.0);
    assert!(Variation::for_style(&[upright], &style, FontStyle::Normal).is_default());
}

#[test]
fn only_axes_that_reach_zero_make_a_face_upright() {
    let normal = |axes: &[Axis]| Capabilities::new(400.0, 100.0, FontStyle::Oblique, axes).normal;
    assert!(normal(&[axis(SLANT, -20.0, -5.0, 0.0)]));
    assert!(normal(&[axis(ITALIC, 0.0, 1.0, 1.0)]));
    assert!(!normal(&[axis(SLANT, -20.0, -5.0, -5.0)]));
    assert!(!normal(&[axis(ITALIC, 1.0, 1.0, 1.0)]));
    assert!(!normal(&[]));
}

#[test]
#[allow(clippy::expect_used, reason = "the licensed variable fonts register")]
fn shaping_locations_match_harfrust_at_varied_instances() {
    use super::super::{FontOrigin, FontRegistry};
    use std::sync::Arc;

    let fixtures = [
        include_bytes!("../../../../../fixtures/fonts/OpenSans-Variable-Subset.ttf").as_slice(),
        include_bytes!("../../../../../fixtures/fonts/fontations/Amstelvar-avar2.A.ttf").as_slice(),
    ];
    let mut registry = FontRegistry::default();
    for bytes in fixtures {
        let id = registry
            .register(bytes.to_vec(), FontOrigin::User)
            .expect("licensed font fixture");
        let face = registry.face(id).expect("registered variable face");
        let reference = face.reference_font().expect("reference face");
        let tables = face.shaping_tables().expect("registered SFNT");
        let expected_axes = reference
            .axes()
            .iter()
            .map(|axis| super::Axis {
                tag: axis.tag().to_be_bytes(),
                min: axis.min_value(),
                default: axis.default_value(),
                max: axis.max_value(),
            })
            .collect::<Vec<_>>();
        assert!(!expected_axes.is_empty());
        assert_eq!(face.axes, expected_axes);
        for fraction in [0.0, 0.1, 0.3, 0.5, 0.9, 1.0] {
            let variation = Variation(Some(Arc::from_iter(face.axes.iter().map(|axis| {
                AxisValue {
                    tag: axis.tag,
                    value: axis.min + fraction * (axis.max - axis.min),
                }
            }))));
            let expected = reference
                .instance_builder()
                .variations(
                    variation
                        .values()
                        .iter()
                        .map(|value| (harfrust::Tag::new(&value.tag), value.value)),
                )
                .build();
            let actual = variation.location(&tables);
            assert!(
                actual
                    .coords()
                    .iter()
                    .map(|coord| coord.to_bits())
                    .eq(expected
                        .normalized_coords()
                        .iter()
                        .map(|coord| coord.to_bits())),
                "axis fraction {fraction}"
            );
        }
    }
}
