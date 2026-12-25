use super::*;

#[test]
fn powers_of_two_match_upstreams_shifts_and_do_not_overflow() {
    for exp in 0..32 {
        assert_eq!(pow2i(exp).to_bits(), ((1_u32 << exp) as f32).to_bits());
        assert_eq!(
            pow2i(-exp).to_bits(),
            (1.0 / (1_u32 << exp) as f32).to_bits()
        );
    }
    assert_eq!(pow2i(32), 4_294_967_296.0);
    assert_eq!(pow2i(33), 8_589_934_592.0);
    assert_eq!(pow2i(i32::MAX), f32::INFINITY);
    assert_eq!(pow2i(i32::MIN), 0.0);
}

#[test]
fn padded_lengths_do_not_overflow() {
    assert_eq!(PaddedBuffer::padded_len(0), Some(LANES));
    assert_eq!(PaddedBuffer::padded_len(9), Some(16));
    assert_eq!(PaddedBuffer::padded_len(usize::MAX), None);
}
