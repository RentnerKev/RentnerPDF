use super::IntegerBuffer;

fn check_signed(value: impl itoa::Integer + Into<i64> + Copy) {
    assert_eq!(
        IntegerBuffer::default().format_signed(value),
        itoa::Buffer::new().format(value).as_bytes(),
    );
}

fn check_unsigned(value: impl itoa::Integer + Into<u64> + Copy) {
    assert_eq!(
        IntegerBuffer::default().format_unsigned(value),
        itoa::Buffer::new().format(value).as_bytes(),
    );
}

#[test]
fn all_8_and_16_bit_values_match_itoa() {
    for value in i8::MIN..=i8::MAX {
        check_signed(value);
    }
    for value in u8::MIN..=u8::MAX {
        check_unsigned(value);
    }
    for value in i16::MIN..=i16::MAX {
        check_signed(value);
    }
    for value in u16::MIN..=u16::MAX {
        check_unsigned(value);
    }
}

#[test]
fn wide_integer_boundaries_match_itoa() {
    for value in [i32::MIN, i32::MIN + 1, i32::MAX - 1, i32::MAX] {
        check_signed(value);
    }
    for value in [i64::MIN, i64::MIN + 1, i64::MAX - 1, i64::MAX] {
        check_signed(value);
    }
    for value in [u32::MAX - 1, u32::MAX] {
        check_unsigned(value);
    }
    for value in [u64::MAX - 1, u64::MAX] {
        check_unsigned(value);
    }
    for exponent in 0..=19 {
        let power = 10_u64.pow(exponent);
        for value in [power - 1, power, power + 1] {
            check_unsigned(value);
            if let Ok(value) = u32::try_from(value) {
                check_unsigned(value);
            }
            if let Ok(value) = i64::try_from(value) {
                check_signed(value);
                check_signed(-value);
            }
            if let Ok(value) = i32::try_from(value) {
                check_signed(value);
                check_signed(-value);
            }
        }
    }

    let mut buffer = IntegerBuffer::default();
    for value in [0, usize::MAX, usize::MAX - 1, 1] {
        assert_eq!(
            buffer.format_unsigned(value as u64),
            itoa::Buffer::new().format(value).as_bytes(),
        );
    }
    assert_eq!(buffer.format_signed(i64::MIN), b"-9223372036854775808");
    assert_eq!(buffer.format_unsigned(0_u8), b"0");
}

#[test]
fn sampled_32_and_64_bit_values_match_itoa() {
    let mut state = 0x7d90_2419_d821_f70b_u64;
    for _ in 0..16_384 {
        // A fixed xorshift sequence exercises both signs and the full widths.
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        check_unsigned(state);
        check_unsigned(state as u32);
        check_signed(state as i64);
        check_signed(state as i32);
    }
}
