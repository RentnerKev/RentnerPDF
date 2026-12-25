use super::*;
use crate::interpreter::syntax::object::FromBytes;

fn lab(dict: &[u8]) -> Lab {
    Lab::new(&Dict::from_bytes(dict).expect("dict parses")).expect("lab")
}

#[test]
fn range_is_sanitised() {
    assert_eq!(
        lab(b"<< /WhitePoint [0.9505 1 1.089] >>").range(),
        DEFAULT_LAB_RANGE
    );
    assert_eq!(
        lab(b"<< /WhitePoint [0.9505 1 1.089] /Range [-20 20 -10 10] >>").range(),
        [-20.0, 20.0, -10.0, 10.0]
    );
    assert_eq!(
        lab(b"<< /WhitePoint [0.9505 1 1.089] /Range [20 -20 -10 10] >>").range(),
        DEFAULT_LAB_RANGE
    );
    assert_eq!(
        lab(b"<< /WhitePoint [0.9505 1 1.089] /Range [-20 20 -10] >>").range(),
        DEFAULT_LAB_RANGE
    );
}
