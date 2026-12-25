use super::*;

fn xyz_to_lab(xyz: [f32; 3], white: [f32; 3]) -> [f32; 3] {
    fn f(t: f32) -> f32 {
        const DELTA: f32 = 6.0 / 29.0;
        if t > DELTA * DELTA * DELTA {
            t.cbrt()
        } else {
            t / (3.0 * DELTA * DELTA) + 4.0 / 29.0
        }
    }

    let [fx, fy, fz] = [0, 1, 2].map(|index| f(xyz[index] / white[index]));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

fn d50_f32() -> [f32; 3] {
    D50.map(|value| value as f32)
}

#[test]
fn lab_white_and_black_map_to_the_white_point_and_zero() {
    let white = lab_to_xyz([100.0, 0.0, 0.0], d50_f32());
    for (value, expected) in white.iter().zip(d50_f32()) {
        assert!((value - expected).abs() < 1e-6, "{white:?}");
    }
    assert_eq!(lab_to_xyz([0.0, 0.0, 0.0], d50_f32()), [0.0; 3]);
}

#[test]
fn lab_round_trips_through_xyz() {
    for lab in [
        [50.0, 20.0, -30.0],
        [5.0, -3.0, 4.0],
        [90.0, 80.0, 70.0],
        [1.0, 0.0, 0.0],
    ] {
        let back = xyz_to_lab(lab_to_xyz(lab, d50_f32()), d50_f32());
        for (value, expected) in back.iter().zip(lab) {
            assert!((value - expected).abs() < 1e-3, "{lab:?} -> {back:?}");
        }
    }
}

#[test]
fn bradford_maps_the_source_white_to_the_destination_white() {
    let d65 = xy_to_xyz(D65_XY);
    let adapted = apply(&bradford(d65, D50).expect("D65 adapts"), d65);
    for (value, expected) in adapted.iter().zip(D50) {
        assert!((value - expected).abs() < 1e-9, "{adapted:?}");
    }
}

#[test]
fn bradford_rejects_whites_without_positive_cone_responses() {
    // Positive whites whose first, second or third cone response is negative, one
    // whose third response is zero within rounding, and non-finite values.
    for white in [
        [0.01, 1.0, 5.0],
        [5.0, 1.0, 0.01],
        [0.01, 1.0, 0.01],
        [0.0, 1.0, 0.066_53],
        [f64::NAN, 1.0, 1.0],
        [f64::INFINITY, 1.0, 1.0],
    ] {
        assert!(bradford(white, D50).is_none(), "{white:?}");
        assert!(bradford(D50, white).is_none(), "{white:?}");
    }
    let adapted = bradford([3.0, 1.0, 15.0], D50).expect("a valid but extreme white");
    assert!(adapted.iter().flatten().all(|value| value.is_finite()));
}

#[test]
fn srgb_matrix_matches_the_icc_srgb_colorants() {
    // The rXYZ/gXYZ/bXYZ tags of the ICC sRGB profiles, as columns.
    let expected = [
        [0.4361, 0.3851, 0.1431],
        [0.2225, 0.7169, 0.0606],
        [0.0139, 0.0971, 0.7141],
    ];
    let actual = linear_srgb_to_xyz_d50();
    for (row, expected_row) in actual.iter().zip(expected) {
        for (value, expected) in row.iter().zip(expected_row) {
            assert!((value - expected).abs() < 2e-4, "{actual:?}");
        }
    }
    let white = apply(xyz_d50_to_linear_srgb(), D50);
    for value in white {
        assert!((value - 1.0).abs() < 1e-9, "{white:?}");
    }
}

#[test]
fn srgb_encoding_matches_the_reference_values() {
    assert_eq!(srgb_encode_u8(0.0), 0);
    assert_eq!(srgb_encode_u8(1.0), 255);
    assert_eq!(srgb_encode_u8(0.215_861), 128);
    assert_eq!(srgb_encode_u8(f32::NAN), 0);
    assert_eq!(srgb_encode_u8(2.0), 255);

    let encoder = SrgbEncoder::get();
    for step in 0..=4096 {
        let linear = step as f32 / 4096.0;
        let exact = srgb_encode(linear) * 255.0;
        let tabled = encoder.encode(linear) as f32;
        assert!(
            (exact - tabled).abs() <= 0.6,
            "{linear}: {exact} vs {tabled}"
        );
    }
}
