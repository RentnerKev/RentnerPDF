use super::RealBuffer;

/// What `ryu` writes, or `None` where it switches to exponent notation.
fn check(value: f32) {
    let mut reference = ryu::Buffer::new();
    let expected = reference.format_finite(value);
    let expected = (!expected.contains('e')).then_some(expected.as_bytes());
    assert_eq!(
        RealBuffer::default().format_finite(value),
        expected,
        "{value:e} ({:#010x})",
        value.to_bits(),
    );
}

fn check_both_signs(bits: u32) {
    check(f32::from_bits(bits));
    check(f32::from_bits(bits | 0x8000_0000));
}

#[test]
fn examples_use_decimal_notation() {
    let format = |value: f32| {
        RealBuffer::default()
            .format_finite(value)
            .map(<[u8]>::to_vec)
    };
    assert_eq!(format(0.5), Some(b"0.5".to_vec()));
    assert_eq!(format(-12.34), Some(b"-12.34".to_vec()));
    assert_eq!(format(841.89), Some(b"841.89".to_vec()));
    assert_eq!(format(0.1), Some(b"0.1".to_vec()));
    // An exact tie rounds to even, where `Display` writes 0.00024414063.
    assert_eq!(format(2_f32.powi(-12)), Some(b"0.00024414062".to_vec()));
    assert_eq!(format(1e-6), Some(b"0.000001".to_vec()));
    assert_eq!(format(9.9e-7), None);
    assert_eq!(format(3e9), Some(b"3000000000.0".to_vec()));
    assert_eq!(format(1e12), Some(b"1000000000000.0".to_vec()));
    assert_eq!(format(1e13), None);
    assert_eq!(format(0.0), Some(b"0.0".to_vec()));
    assert_eq!(format(-0.0), Some(b"-0.0".to_vec()));
    assert_eq!(format(f32::MAX), None);
    assert_eq!(format(f32::MIN_POSITIVE), None);
    assert_eq!(format(f32::NAN), None);
    assert_eq!(format(f32::INFINITY), None);
}

#[test]
fn every_exponent_matches_ryu_at_powers_of_two_and_mantissa_edges() {
    for exponent in 0..255_u32 {
        for mantissa in [0, 1, 2, 3, 0x40_0000, 0x7f_fffe, 0x7f_ffff] {
            check_both_signs((exponent << 23) | mantissa);
        }
    }
}

#[test]
fn notation_boundaries_match_ryu() {
    for boundary in [1e-6_f32, 1e-5, 0.1, 1.0, 1e7, 2_147_483_648.0, 1e13, 1e14] {
        let bits = boundary.to_bits();
        for offset in 0..64 {
            check_both_signs(bits - offset);
            check_both_signs(bits + offset);
        }
    }
}

#[test]
fn sampled_values_match_ryu() {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    for _ in 0..1 << 18 {
        // A fixed xorshift sequence covers every exponent and both signs.
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let value = f32::from_bits(state as u32);
        if value.is_finite() {
            check(value);
        }
        // Coordinates with two decimals, as layouts often produce.
        check((state % 100_000_000) as f32 / 100.0);
    }
}

#[test]
#[ignore = "checks all 2^32 bit patterns; run in release: \
            cargo test --release -p rentnerpdf-pdf --lib writer::real -- --ignored"]
fn every_finite_f32_matches_ryu() {
    let threads = std::thread::available_parallelism().map_or(1, usize::from) as u64;
    let chunk = (1_u64 << 32).div_ceil(threads);
    std::thread::scope(|scope| {
        for thread in 0..threads {
            scope.spawn(move || {
                let end = ((thread + 1) * chunk).min(1 << 32);
                for bits in thread * chunk..end {
                    let value = f32::from_bits(bits as u32);
                    if value.is_finite() {
                        check(value);
                    }
                }
            });
        }
    });
}
