use super::*;

/// Encodes a `curv` element.
pub(in crate::interpreter::color::icc) fn curv(samples: &[u16]) -> Vec<u8> {
    let mut data = b"curv\0\0\0\0".to_vec();
    data.extend_from_slice(&(samples.len() as u32).to_be_bytes());
    for sample in samples {
        data.extend_from_slice(&sample.to_be_bytes());
    }
    data
}

/// Encodes a `para` element.
pub(in crate::interpreter::color::icc) fn para(function_type: u16, params: &[f64]) -> Vec<u8> {
    let mut data = b"para\0\0\0\0".to_vec();
    data.extend_from_slice(&function_type.to_be_bytes());
    data.extend_from_slice(&[0, 0]);
    for param in params {
        data.extend_from_slice(&((param * 65536.0).round() as i32).to_be_bytes());
    }
    data
}

fn parse(data: &[u8]) -> Curve {
    let (curve, len) = Curve::parse(data).expect("curve parses");
    assert_eq!(len, data.len());
    curve
}

fn assert_close(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 1e-4, "{actual} vs {expected}");
}

#[test]
fn curv_identity_gamma_and_table() {
    let identity = parse(&curv(&[]));
    assert_eq!(identity, Curve::Identity);
    assert_close(identity.eval(0.3), 0.3);

    let gamma = parse(&curv(&[0x0233])); // 2.2 in u8Fixed8Number
    assert_close(gamma.eval(0.5), 0.5f32.powf(563.0 / 256.0));

    let table = parse(&curv(&[0, 0x8000, 0xffff]));
    assert_close(table.eval(0.0), 0.0);
    assert_close(table.eval(0.25), 0.5 * 32768.0 / 65535.0);
    assert_close(table.eval(1.0), 1.0);
    assert_close(table.eval(2.0), 1.0);
    assert_close(table.eval(-1.0), 0.0);
}

#[test]
fn para_function_types() {
    let type0 = parse(&para(0, &[2.0]));
    assert_close(type0.eval(0.5), 0.25);

    // Type 1: (a·x + b)^g for x >= -b/a, else 0.
    let type1 = parse(&para(1, &[2.0, 2.0, -0.5]));
    assert_close(type1.eval(0.2), 0.0);
    assert_close(type1.eval(0.5), 0.25);

    // Type 2: (a·x + b)^g + c for x >= -b/a, else c.
    let type2 = parse(&para(2, &[1.0, 1.0, -0.5, 0.25]));
    assert_close(type2.eval(0.25), 0.25);
    assert_close(type2.eval(0.75), 0.5);

    // Type 3 with the sRGB parameters.
    let srgb = parse(&para(
        3,
        &[2.4, 1.0 / 1.055, 0.055 / 1.055, 1.0 / 12.92, 0.04045],
    ));
    assert_close(srgb.eval(0.02), 0.02 / 12.92);
    assert_close(srgb.eval(0.5), ((0.5 + 0.055) / 1.055f32).powf(2.4));

    // Type 4: (a·x + b)^g + e for x >= d, else c·x + f.
    let type4 = parse(&para(4, &[1.0, 0.5, 0.0, 0.5, 0.5, 0.25, 0.1]));
    assert_close(type4.eval(0.4), 0.3);
    assert_close(type4.eval(0.6), 0.55);
}

#[test]
fn malformed_curves_are_rejected() {
    assert!(Curve::parse(b"curv").is_none());
    assert!(Curve::parse(&curv(&[1, 2, 3])[..15]).is_none());
    assert!(Curve::parse(&para(5, &[1.0])).is_none());
    assert!(Curve::parse(&para(4, &[1.0, 1.0])).is_none());
    // Division by zero in the threshold of type 1.
    assert!(Curve::parse(&para(1, &[1.0, 0.0, 0.5])).is_none());
    assert!(Curve::parse(b"text\0\0\0\0\0\0\0\0").is_none());
    let mut huge = b"curv\0\0\0\0".to_vec();
    huge.extend_from_slice(&u32::MAX.to_be_bytes());
    assert!(Curve::parse(&huge).is_none());
    // The largest accepted count without the data to back it.
    let mut unbacked = b"curv\0\0\0\0".to_vec();
    unbacked.extend_from_slice(&(MAX_CURVE_ENTRIES as u32).to_be_bytes());
    unbacked.extend_from_slice(&[0; 6]);
    assert!(Curve::parse(&unbacked).is_none());
}

#[test]
fn negative_bases_count_as_zero() {
    // Type 3 with d = 0: a·x + b < 0 below x = 0.5 although x >= d. A fractional power
    // of the negative base would be NaN; like LittleCMS, it counts as zero.
    let type3 = parse(&para(3, &[2.2, 1.0, -0.5, 0.0, 0.0]));
    assert_close(type3.eval(0.25), 0.0);
    assert_close(type3.eval(0.75), 0.25f32.powf(2.2));
    // A negative slope: the base falls below zero above x = 0.5.
    let type4 = parse(&para(4, &[1.0, -1.0, 0.5, 0.0, 0.0, 0.1, 0.0]));
    assert_close(type4.eval(0.25), 0.35);
    assert_close(type4.eval(0.75), 0.1);
    for step in 0..=20 {
        let x = step as f32 / 20.0;
        assert!((0.0..=1.0).contains(&type3.eval(x)), "{x}");
        assert!((0.0..=1.0).contains(&type4.eval(x)), "{x}");
    }
}

#[test]
fn degenerate_parameters_stay_in_range() {
    let negative_base = parse(&para(0, &[-2.0]));
    assert_close(negative_base.eval(0.0), 1.0);
    assert!((0.0..=1.0).contains(&negative_base.eval(0.5)));
    let offset = parse(&para(4, &[1.0, 1.0, 0.0, 0.0, 0.0, 5.0, 0.0]));
    assert_close(offset.eval(0.5), 1.0);
}
