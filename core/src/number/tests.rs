use proptest::prelude::*;

use super::{clamp, parse_decimal};

/// The bits, so that `-0.0` is not `0.0`.
fn bits(value: Option<f64>) -> Option<u64> {
    value.map(f64::to_bits)
}

#[test]
fn reads_what_the_standard_library_reads() {
    for text in [
        "0",
        "-0",
        "+0.0",
        "1",
        "-1.5",
        ".5",
        "5.",
        "-.002",
        "+.75",
        "00012.50",
        "612.283",
        "841.889763779527",
        "0.30000000000000004",
        "9007199254740993",
        "9007199254740992",
        "18446744073709551615",
        "1844674407370955161.5",
        "0.1234567890123456789",
        "1e3",
        "1.5E-3",
        "2e+22",
        "1e400",
        "-1e400",
        "1e-400",
        "0e999999999999",
        "0.0000000001",
    ] {
        assert_eq!(bits(parse_decimal(text)), bits(text.parse().ok()), "{text}");
    }
    for text in [
        "", "+", "-", ".", "-.", "e5", "1e", "1e+", "1.2.3", "1-2", "--1", "1 ", "x",
    ] {
        assert_eq!(parse_decimal(text), None, "{text}");
        assert!(text.parse::<f64>().is_err(), "{text}");
    }
}

#[test]
fn long_numbers_stay_close() {
    let zeros = "0".repeat(200);
    for text in [
        "3.14159265358979323846264338327950288",
        "123456789012345678901234567890.5",
        "1.7976931348623157e308",
        &format!("1{zeros}"),
        &format!("0.{zeros}123456789"),
    ] {
        let expected: f64 = text.parse().unwrap();
        let actual = parse_decimal(text).unwrap();
        assert!(
            (actual / expected - 1.0).abs() < 1e-14,
            "{text}: {actual} instead of {expected}"
        );
    }
}

proptest! {
    #[test]
    fn short_numbers_are_exact(text in "[+-]?[0-9]{1,10}(\\.[0-9]{0,9})?") {
        prop_assert_eq!(bits(parse_decimal(&text)), bits(text.parse().ok()));
    }

    #[test]
    fn nineteen_digits_are_exact(digits in any::<u64>(), places in 0usize..=19) {
        let digits = format!("{:020}", digits % 10_000_000_000_000_000_000);
        let (whole, fraction) = digits.split_at(20 - places);
        let text = format!("{whole}.{fraction}");
        prop_assert_eq!(bits(parse_decimal(&text)), bits(text.parse().ok()));
    }

    #[test]
    fn refuses_what_the_standard_library_refuses(text in "[-+.0-9e]{0,8}") {
        prop_assert_eq!(parse_decimal(&text).is_some(), text.parse::<f64>().is_ok());
    }
}

#[test]
fn clamps_like_the_standard_library() {
    for value in [-1.0, 0.0, 0.25, 1.0, 2.0, f64::INFINITY, f64::NAN] {
        assert_eq!(
            clamp(value, 0.0, 1.0).to_bits(),
            value.clamp(0.0, 1.0).to_bits()
        );
    }
}
