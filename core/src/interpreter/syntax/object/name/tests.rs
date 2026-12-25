use crate::interpreter::syntax::object::Name;
use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::reader::ReaderExt;
use std::ops::Deref;

#[test]
fn display() {
    let name = Reader::new(b"/Test")
        .read_without_context::<Name<'_>>()
        .unwrap();

    assert_eq!(format!("{name}"), "/Test");
}

#[test]
fn name_1() {
    assert_eq!(
        Reader::new("/".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b""
    );
}

#[test]
fn name_2() {
    assert!(
        Reader::new("dfg".as_bytes())
            .read_without_context::<Name<'_>>()
            .is_none()
    );
}

#[test]
fn name_3() {
    assert_eq!(
        Reader::new("/AB#FG".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"AB#FG"
    );
}

#[test]
fn name_4() {
    assert_eq!(
        Reader::new("/Name1".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"Name1"
    );
}

#[test]
fn name_5() {
    assert_eq!(
        Reader::new("/ASomewhatLongerName".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"ASomewhatLongerName"
    );
}

#[test]
fn name_6() {
    assert_eq!(
        Reader::new("/A;Name_With-Various***Characters?".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"A;Name_With-Various***Characters?"
    );
}

#[test]
fn name_7() {
    assert_eq!(
        Reader::new("/1.2".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"1.2"
    );
}

#[test]
fn name_8() {
    assert_eq!(
        Reader::new("/$$".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"$$"
    );
}

#[test]
fn name_9() {
    assert_eq!(
        Reader::new("/@pattern".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"@pattern"
    );
}

#[test]
fn name_10() {
    assert_eq!(
        Reader::new("/.notdef".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b".notdef"
    );
}

#[test]
fn name_11() {
    assert_eq!(
        Reader::new("/lime#20Green".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"lime Green"
    );
}

#[test]
fn name_12() {
    assert_eq!(
        Reader::new("/paired#28#29parentheses".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"paired()parentheses"
    );
}

#[test]
fn name_13() {
    assert_eq!(
        Reader::new("/The_Key_of_F#23_Minor".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"The_Key_of_F#_Minor"
    );
}

#[test]
fn name_14() {
    assert_eq!(
        Reader::new("/A#42".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"AB"
    );
}

#[test]
fn name_15() {
    assert_eq!(
        Reader::new("/A#3b".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"A;"
    );
}

#[test]
fn name_16() {
    assert_eq!(
        Reader::new("/A#3B".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"A;"
    );
}

#[test]
fn name_17() {
    assert_eq!(
        Reader::new("/k1  ".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"k1"
    );
}

#[test]
fn name_18() {
    assert_eq!(
        Reader::new("/#".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"#"
    );
}

#[test]
fn name_19() {
    assert_eq!(
        Reader::new("/A#4".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"A#4"
    );
}

#[test]
fn name_20() {
    assert_eq!(
        Reader::new("/#2#23".as_bytes())
            .read_without_context::<Name<'_>>()
            .unwrap()
            .deref(),
        b"#2#"
    );
}
