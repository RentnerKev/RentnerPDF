use super::find_needle;

#[test]
fn find_needle_finds_the_first_occurrence() {
    assert_eq!(find_needle(b"EI EI", b"EI"), Some(0));
    assert_eq!(find_needle(b"xEIEI", b"EI"), Some(1));
    assert_eq!(find_needle(b"EEI", b"EI"), Some(1));
    assert_eq!(find_needle(b"endstreaendstream", b"endstream"), Some(8));
    assert_eq!(find_needle(b"BI", b"B"), Some(0));
}

#[test]
fn find_needle_without_a_match() {
    assert_eq!(find_needle(b"", b"EI"), None);
    assert_eq!(find_needle(b"E", b"EI"), None);
    assert_eq!(find_needle(b"xxE", b"EI"), None);
    assert_eq!(find_needle(b"endstrea", b"endstream"), None);
}

#[test]
fn find_needle_with_an_empty_needle() {
    assert_eq!(find_needle(b"abc", b""), Some(0));
    assert_eq!(find_needle(b"", b""), Some(0));
}
