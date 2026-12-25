use super::integer;

#[test]
fn integer_options_are_not_wrapped_like_napi_uint32() {
    assert_eq!(integer(0.0, 1024), Some(0));
    assert_eq!(integer(-0.0, 1024), Some(0));
    assert_eq!(integer(1024.0, 1024), Some(1024));
    assert_eq!(integer(f64::from(u32::MAX), u32::MAX), Some(u32::MAX));
    for number in [
        -1.0,
        1.5,
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        1025.0,
    ] {
        assert_eq!(integer(number, 1024), None, "{number}");
    }
    assert_eq!(integer(4_294_967_296.0, u32::MAX), None);
    assert_eq!(integer(5e9, u32::MAX), None);
}
