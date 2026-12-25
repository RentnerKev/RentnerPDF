use crate::interpreter::syntax::object::Null;
use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::reader::ReaderExt;

#[test]
fn display() {
    assert_eq!(format!("{}", Null), "null");
}

#[test]
fn null() {
    assert_eq!(
        Reader::new("null".as_bytes())
            .read_without_context::<Null>()
            .unwrap(),
        Null
    );
}

#[test]
fn null_trailing() {
    assert!(
        Reader::new("nullabs".as_bytes())
            .read_without_context::<Null>()
            .is_none()
    );
}
