use crate::interpreter::syntax::object::{MaybeRef, Number, ObjRef};
use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::reader::ReaderExt;

#[test]
fn display() {
    assert_eq!(format!("{}", ObjRef::new(34, 1)), "34 1 R");
    assert_eq!(format!("{}", MaybeRef::NotRef(Number::from_i32(12))), "12");
}

#[test]
fn ref_1() {
    assert_eq!(
        Reader::new("34 1 R".as_bytes())
            .read_without_context::<ObjRef>()
            .unwrap(),
        ObjRef::new(34, 1)
    );
}

#[test]
fn ref_trailing() {
    assert_eq!(
        Reader::new("256 0 R (hi)".as_bytes())
            .read_without_context::<ObjRef>()
            .unwrap(),
        ObjRef::new(256, 0)
    );
}

#[test]
fn ref_invalid_1() {
    assert!(
        Reader::new("256 R".as_bytes())
            .read_without_context::<ObjRef>()
            .is_none()
    );
}

#[test]
fn ref_invalid_2() {
    assert!(
        Reader::new("256 257".as_bytes())
            .read_without_context::<ObjRef>()
            .is_none()
    );
}

#[test]
fn ref_above_i32_max() {
    assert_eq!(
        Reader::new("2147483648 0 R".as_bytes())
            .read_without_context::<ObjRef>()
            .unwrap(),
        ObjRef::new(2_147_483_648, 0)
    );
    assert_eq!(
        Reader::new("4294967295 0 R".as_bytes())
            .read_without_context::<ObjRef>()
            .unwrap(),
        ObjRef::new(u32::MAX, 0)
    );
}

#[test]
fn ref_invalid_object_number() {
    for input in ["4294967296 0 R", "-1 0 R"] {
        assert!(
            Reader::new(input.as_bytes())
                .read_without_context::<ObjRef>()
                .is_none()
        );
    }
}
