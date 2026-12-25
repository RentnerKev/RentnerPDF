use super::{Limits, limit_u64, limit_usize};
use crate::ErrorCode;

#[test]
fn invalid_resource_limits_are_rejected() {
    for value in [-1.0, f64::NEG_INFINITY, f64::NAN] {
        assert!(limit_usize(value).is_err_and(|error| error.code() == ErrorCode::InvalidDocument));
        assert!(limit_u64(value).is_err_and(|error| error.code() == ErrorCode::InvalidDocument));
    }
    assert!(
        Limits::default()
            .set_by_name("maxWidgets", 1.0)
            .is_err_and(|error| error.code() == ErrorCode::InvalidDocument
                && error.message() == "unknown limit maxWidgets")
    );
}

#[test]
fn valid_resource_limits_keep_their_existing_values() {
    let mut limits = Limits::default();
    for (value, expected) in [(0.0, 0), (-0.0, 0), (12.0, 12), (12.5, 12)] {
        assert!(limits.set_by_name("maxPages", value).is_ok());
        assert_eq!(limits.max_pages, expected);
        assert!(limits.set_by_name("maxImagePixels", value).is_ok());
        assert_eq!(limits.max_image_pixels, expected as u64);
    }
    assert!(limits.set_by_name("maxPages", f64::MAX).is_ok());
    assert_eq!(limits.max_pages, usize::MAX - 1);
    assert!(limits.set_by_name("maxImagePixels", f64::MAX).is_ok());
    assert_eq!(limits.max_image_pixels, u64::MAX - 1);
    assert!(limits.set_by_name("maxPages", f64::INFINITY).is_ok());
    assert_eq!(limits.max_pages, usize::MAX);
    assert!(limits.set_by_name("maxImagePixels", f64::INFINITY).is_ok());
    assert_eq!(limits.max_image_pixels, u64::MAX);
}
