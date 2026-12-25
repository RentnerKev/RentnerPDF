use crate::interpreter::syntax::object::{Array, Dict, Name, Null, Number, Object, Stream, String};
use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::reader::{ReaderContext, ReaderExt};

fn object_impl(data: &[u8]) -> Option<Object<'_>> {
    let mut r = Reader::new(data);
    r.read_with_context::<Object<'_>>(&ReaderContext::dummy())
}

#[test]
fn deeply_nested_arrays() {
    let data = format!("{}0{}", "[".repeat(5000), "]".repeat(5000));
    assert!(object_impl(data.as_bytes()).is_none());
}

#[test]
fn deeply_nested_dictionaries() {
    let data = format!("{}0{}", "<< /X ".repeat(5000), " >>".repeat(5000));
    assert!(object_impl(data.as_bytes()).is_none());
}

#[test]
fn null() {
    assert!(matches!(object_impl(b"null").unwrap(), Object::Null(_)));
}

#[test]
fn bool() {
    assert!(matches!(object_impl(b"true").unwrap(), Object::Boolean(_)));
}

#[test]
fn number() {
    assert!(matches!(object_impl(b"34.5").unwrap(), Object::Number(_)));
}

#[test]
fn string_1() {
    assert!(matches!(object_impl(b"(Hi)").unwrap(), Object::String(_)));
}

#[test]
fn string_2() {
    assert!(matches!(object_impl(b"<34>").unwrap(), Object::String(_)));
}

#[test]
fn name() {
    assert!(matches!(object_impl(b"/Name").unwrap(), Object::Name(_)));
}

#[test]
fn dict() {
    assert!(matches!(
        object_impl(b"<</Entry 45>>").unwrap(),
        Object::Dict(_)
    ));
}

#[test]
fn array() {
    assert!(matches!(object_impl(b"[45]").unwrap(), Object::Array(_)));
}

#[test]
fn stream() {
    assert!(matches!(
        object_impl(b"<< /Length 3 >> stream\nabc\nendstream").unwrap(),
        Object::Stream(_)
    ));
}

#[test]
fn display() {
    let cases: &[(&[u8], &str)] = &[
        (b"null", "null"),
        (b"true", "true"),
        (b"34.5", "34.5"),
        (b"(Hi)", "\"Hi\""),
        (b"/Name", "/Name"),
        (b"[45]", "[45]"),
        (b"<</Entry 45>>", "<< /Entry 45 >>"),
        (b"<< /Length 3 >> stream\nabc\nendstream", "Stream (len: 3)"),
    ];

    for (input, expected) in cases {
        assert_eq!(format!("{}", object_impl(input).unwrap()), *expected);
    }
}

#[test]
#[cfg(target_pointer_width = "64")]
fn object_sizes() {
    assert!(size_of::<Object<'_>>() <= 48);
    assert_eq!(size_of::<Array<'_>>(), 32);
    assert_eq!(size_of::<Dict<'_>>(), 8);
    assert!(size_of::<Name<'_>>() <= 40);
    assert_eq!(size_of::<Null>(), 0);
    assert_eq!(size_of::<Number>(), 16);
    assert_eq!(size_of::<Stream<'_>>(), 24);
    assert!(size_of::<String<'_>>() <= 40);
}
