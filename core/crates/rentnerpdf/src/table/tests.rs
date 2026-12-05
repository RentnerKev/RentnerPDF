//! Number formatting of `value` cells and running sums.

use super::format_value;
use crate::ir::NumberFormat;

fn euro() -> NumberFormat {
    NumberFormat {
        minor_units: Some(2),
        decimal: Some(",".into()),
        group: Some(".".into()),
        prefix: None,
        suffix: Some(" €".into()),
    }
}

#[test]
fn formats_minor_units_with_separators() {
    assert_eq!(format_value(123_456, Some(&euro())), "1.234,56 €");
    assert_eq!(format_value(5, Some(&euro())), "0,05 €");
    assert_eq!(format_value(-100_000_000, Some(&euro())), "-1.000.000,00 €");
    assert_eq!(format_value(0, Some(&euro())), "0,00 €");
    assert_eq!(format_value(1234, None), "1234");
    assert_eq!(format_value(-7, None), "-7");
    let dollars = NumberFormat {
        minor_units: Some(2),
        group: Some(",".into()),
        prefix: Some("$".into()),
        ..NumberFormat::default()
    };
    assert_eq!(format_value(-123_456_789, Some(&dollars)), "-$1,234,567.89");
}

#[test]
fn formats_magnitudes_on_both_sides_of_the_u64_limit() {
    let bound = i128::from(u64::MAX);
    for value in [
        i128::MIN,
        i128::MAX,
        i128::from(i64::MIN),
        bound,
        -bound,
        bound + 1,
        -bound - 1,
    ] {
        assert_eq!(format_value(value, None), value.to_string());
    }
    assert_eq!(
        format_value(-bound, Some(&euro())),
        "-184.467.440.737.095.516,15 €"
    );
    assert_eq!(
        format_value(-bound - 1, Some(&euro())),
        "-184.467.440.737.095.516,16 €"
    );
}
