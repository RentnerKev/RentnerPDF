use super::{MAX_CODE_BITS, MAX_HEADER_CODE_BITS, lengths};

#[test]
fn limits_skewed_lengths_to_a_complete_tree() {
    let mut frequencies = [1_u32; 22];
    for index in 2..frequencies.len() {
        frequencies[index] = frequencies[index - 1] + frequencies[index - 2];
    }

    for (frequencies, limit) in [
        (frequencies, MAX_CODE_BITS),
        (
            std::array::from_fn(|i| if i < 13 { frequencies[i] } else { 0 }),
            MAX_HEADER_CODE_BITS,
        ),
    ] {
        let widths = lengths(&frequencies, limit);
        let mut used = 0;
        for (&width, frequency) in widths.iter().zip(frequencies) {
            if frequency == 0 {
                assert_eq!(width, 0);
            } else {
                assert!((1..=limit).contains(&width));
                used += 1 << (limit - width);
            }
        }
        assert_eq!(used, 1 << limit);
    }
}
