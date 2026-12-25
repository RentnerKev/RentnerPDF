use crate::interpreter::syntax::object::Number;
use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::reader::ReaderExt;

#[test]
fn display() {
    assert_eq!(format!("{}", Number::from_i32(10)), "10");
    assert_eq!(format!("{}", Number::from_f32(10.0)), "10.0");
    assert_eq!(format!("{}", Number::from_f32(10.5)), "10.5");
}

#[test]
fn int_1() {
    assert_eq!(
        Reader::new("0".as_bytes())
            .read_without_context::<i32>()
            .unwrap(),
        0
    );
}

#[test]
fn int_3() {
    assert_eq!(
        Reader::new("+32".as_bytes())
            .read_without_context::<i32>()
            .unwrap(),
        32
    );
}

#[test]
fn int_4() {
    assert_eq!(
        Reader::new("-32".as_bytes())
            .read_without_context::<i32>()
            .unwrap(),
        -32
    );
}

#[test]
fn int_6() {
    assert_eq!(
        Reader::new("98349".as_bytes())
            .read_without_context::<i32>()
            .unwrap(),
        98349
    );
}

#[test]
fn int_7() {
    assert_eq!(
        Reader::new("003245".as_bytes())
            .read_without_context::<i32>()
            .unwrap(),
        3245
    );
}

#[test]
fn int_min_stays_integer() {
    let number = Reader::new("-9223372036854775808".as_bytes())
        .read_without_context::<Number>()
        .unwrap();
    assert_eq!(number.0, super::InternalNumber::Integer(i64::MIN));
    assert_eq!(number.as_i64(), i64::MIN);
}

#[test]
fn real_1() {
    assert_eq!(
        Reader::new("3".as_bytes())
            .read_without_context::<f32>()
            .unwrap(),
        3.0
    );
}

#[test]
fn real_3() {
    assert_eq!(
        Reader::new("+32".as_bytes())
            .read_without_context::<f32>()
            .unwrap(),
        32.0
    );
}

#[test]
fn real_4() {
    assert_eq!(
        Reader::new("-32".as_bytes())
            .read_without_context::<f32>()
            .unwrap(),
        -32.0
    );
}

#[test]
fn real_5() {
    assert_eq!(
        Reader::new("-32.01".as_bytes())
            .read_without_context::<f32>()
            .unwrap(),
        -32.01
    );
}

#[test]
fn real_6() {
    assert_eq!(
        Reader::new("-.345".as_bytes())
            .read_without_context::<f32>()
            .unwrap(),
        -0.345
    );
}

#[test]
fn real_7() {
    assert_eq!(
        Reader::new("-.00143".as_bytes())
            .read_without_context::<f32>()
            .unwrap(),
        -0.00143
    );
}

#[test]
fn real_8() {
    assert_eq!(
        Reader::new("-12.0013".as_bytes())
            .read_without_context::<f32>()
            .unwrap(),
        -12.0013
    );
}

#[test]
fn real_9() {
    assert_eq!(
        Reader::new("98349.432534".as_bytes())
            .read_without_context::<f32>()
            .unwrap(),
        98_349.43
    );
}

#[test]
fn real_10() {
    assert_eq!(
        Reader::new("-34534656.34".as_bytes())
            .read_without_context::<f32>()
            .unwrap(),
        -34534656.34
    );
}

#[test]
fn real_failing() {
    assert!(
        Reader::new("+abc".as_bytes())
            .read_without_context::<f32>()
            .is_none()
    );
}

#[test]
fn number_1() {
    assert_eq!(
        Reader::new("+32".as_bytes())
            .read_without_context::<Number>()
            .unwrap()
            .as_f64() as f32,
        32.0
    );
}

#[test]
fn number_2() {
    assert_eq!(
        Reader::new("-32.01".as_bytes())
            .read_without_context::<Number>()
            .unwrap()
            .as_f64() as f32,
        -32.01
    );
}

#[test]
fn number_3() {
    assert_eq!(
        Reader::new("-.345".as_bytes())
            .read_without_context::<Number>()
            .unwrap()
            .as_f64() as f32,
        -0.345
    );
}

#[test]
fn large_number() {
    assert_eq!(
        Reader::new("38359922".as_bytes())
            .read_without_context::<Number>()
            .unwrap()
            .as_i64(),
        38359922
    );
}

#[test]
fn large_number_2() {
    assert_eq!(
        Reader::new("4294966260".as_bytes())
            .read_without_context::<u32>()
            .unwrap(),
        4294966260
    );
}

#[test]
fn twenty_digit_real_does_not_wrap() {
    let got = Reader::new("190.50000762939453225".as_bytes())
        .read_without_context::<Number>()
        .unwrap()
        .as_f64();
    assert_eq!(got, 190.500_007_629_394_53);
}

#[test]
fn nineteen_digit_real_stays_exact() {
    let got = Reader::new("190.5000076293945313".as_bytes())
        .read_without_context::<Number>()
        .unwrap()
        .as_f64();
    assert_eq!(got, 190.500_007_629_394_53);
}

#[test]
fn oversized_integer_uses_float_fallback() {
    let n = Reader::new("9999999999999999999".as_bytes())
        .read_without_context::<Number>()
        .unwrap();
    assert_eq!(n.as_f64(), 9_999_999_999_999_999_999_u64 as f64);
    assert_eq!(n.as_i64(), i64::MAX);
}

#[test]
fn oversized_negative_integer_uses_float_fallback() {
    let n = Reader::new("-1234567890123456789012345".as_bytes())
        .read_without_context::<Number>()
        .unwrap();
    assert_eq!(n.as_f64(), -1.234_567_890_123_456_8e24);
    assert_eq!(n.as_i64(), i64::MIN);
}

#[test]
fn integer_overflow_then_fraction_uses_float_fallback() {
    let got = Reader::new("12345678901234567890123.456".as_bytes())
        .read_without_context::<Number>()
        .unwrap()
        .as_f64();
    assert_eq!(got, 1.234_567_890_123_456_8e22);
}

#[test]
fn f32_max_uses_float_fallback() {
    let got = Reader::new("340282346638528859811704183484516925440".as_bytes())
        .read_without_context::<f32>()
        .unwrap();
    assert_eq!(got, f32::MAX);
}

#[test]
fn float_fallback_ignores_trailing_minus() {
    let input = "1234567890123456789012345-123".as_bytes();
    let mut reader = Reader::new(input);
    let got = reader.read_without_context::<Number>().unwrap().as_f64();
    assert_eq!(got, 1.234_567_890_123_456_8e24);
    assert_eq!(reader.offset(), input.len());
}
