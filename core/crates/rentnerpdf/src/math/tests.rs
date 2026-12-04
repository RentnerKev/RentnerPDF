use super::{sin_cos_degrees, tan_degrees};

#[test]
fn trigonometry_is_exact_at_right_angles() {
    for (degrees, expected) in [
        (0.0, (0.0, 1.0)),
        (90.0, (1.0, 0.0)),
        (180.0, (0.0, -1.0)),
        (270.0, (-1.0, 0.0)),
        (-90.0, (-1.0, 0.0)),
        (450.0, (1.0, 0.0)),
    ] {
        assert_eq!(sin_cos_degrees(degrees), expected, "{degrees}°");
    }
    let (sin, cos) = sin_cos_degrees(30.0);
    assert!((sin - 0.5).abs() < 1e-15 && (cos - 0.75_f64.sqrt()).abs() < 1e-15);
    let (sin, cos) = sin_cos_degrees(-137.25);
    assert!((sin * sin + cos * cos - 1.0).abs() < 1e-15);
}

#[test]
fn tangents_are_missing_only_at_odd_right_angles() {
    assert_eq!(tan_degrees(0.0), Some(0.0));
    assert!(tan_degrees(45.0).is_some_and(|tan| (tan - 1.0).abs() < 1e-15));
    assert_eq!(tan_degrees(90.0), None);
    assert_eq!(tan_degrees(-270.0), None);
}
