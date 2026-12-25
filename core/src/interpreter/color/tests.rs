use super::*;
use crate::interpreter::syntax::object::FromBytes;

#[test]
fn to_rgba_matches_the_allocating_conversion() {
    let lab = b"<< /WhitePoint [0.9505 1 1.089] /Range [-60 50 -40 90] >>";
    let lab = Lab::new(&Dict::from_bytes(lab).expect("dict parses")).expect("Lab");
    let spaces = icc::tests::sample_profiles()
        .map(ColorSpaceType::ICCBased)
        .into_iter()
        .chain([ColorSpaceType::Lab(lab)])
        .map(|space| ColorSpace(Arc::new(space)));
    let inputs: [&[f32]; 10] = [
        &[],
        &[0.3],
        &[0.2, 0.9],
        &[0.1, 0.5, 0.7],
        &[0.6, 0.2, 0.4, 0.3],
        &[0.6, 0.2, 0.4, 0.3, 0.9],
        &[-0.5, 1.5, 0.5, 2.0],
        &[55.0, -20.0, 70.0],
        &[100.0, -128.0, 127.0],
        &[f32::NAN, 0.5, 0.5],
    ];
    for space in spaces {
        for input in inputs {
            let fast = space.to_rgba(input, 0.6).to_rgba8();
            let allocating = space
                .to_alpha_color(input, 0.6)
                .unwrap_or(AlphaColor::BLACK)
                .to_rgba8();
            assert_eq!(fast, allocating, "{space:?} {input:?}");
        }
    }
}
