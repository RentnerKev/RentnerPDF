use super::super::from_slice;

#[test]
fn decimals_round_once_at_fast_path_boundaries() {
    for text in [
        "9007199254740991e-22",
        "9007199254740991e22",
        "9007199254740993e-22",
        "999999999999999999999999999999e-23",
        "1.234567890123456789e23",
        "2.4703282292062327e-324",
        "2.4703282292062328e-324",
        "1.7976931348623157e308",
        "-0.0",
        "-1e-500",
    ] {
        assert_eq!(
            from_slice::<f64>(text.as_bytes()).ok().map(f64::to_bits),
            text.parse::<f64>().ok().map(f64::to_bits),
            "{text}",
        );
    }
}
