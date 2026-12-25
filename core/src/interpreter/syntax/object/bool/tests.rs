use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::reader::ReaderExt;

#[test]
fn bool_true() {
    assert!(
        Reader::new("true".as_bytes())
            .read_without_context::<bool>()
            .unwrap()
    );
}

#[test]
fn bool_false() {
    assert!(
        !Reader::new("false".as_bytes())
            .read_without_context::<bool>()
            .unwrap()
    );
}

#[test]
fn bool_trailing() {
    assert!(
        Reader::new("trueabdf".as_bytes())
            .read_without_context::<bool>()
            .is_none()
    );
}
