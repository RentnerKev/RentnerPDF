use super::{Width, read_encoding, read_widths};
use crate::interpreter::syntax::object::{Dict, FromBytes};

fn widths(dict: &[u8]) -> Option<Vec<Option<f32>>> {
    let dict = Dict::from_bytes(dict).expect("valid dictionary");
    let (widths, _) = read_widths(&dict, &Dict::default())?;
    Some(
        widths
            .into_iter()
            .map(|width| match width {
                Width::Value(width) => Some(width),
                Width::Missing => None,
            })
            .collect(),
    )
}

#[test]
fn widths_cover_the_single_byte_codes() {
    let last = widths(b"<< /FirstChar 254 /LastChar 257 /Widths [1 2 3 4] >>").expect("widths");
    assert_eq!(last.len(), 256);
    assert_eq!(last[253], None);
    assert_eq!(last[254..], [Some(1.0), Some(2.0)]);

    assert_eq!(widths(b"<< /FirstChar 2 /LastChar 1 /Widths [1] >>"), None);
    assert_eq!(widths(b"<< /FirstChar 2 /Widths [1] >>"), Some(Vec::new()));
}

#[test]
fn huge_first_codes_allocate_nothing() {
    let none = widths(b"<< /FirstChar 1000000000000 /LastChar 1000000000001 /Widths [1 2] >>")
        .expect("widths");
    assert!(none.iter().all(Option::is_none));
}

#[test]
fn differences_saturate_at_the_largest_code() {
    let dict = Dict::from_bytes(
        b"<< /Encoding << /Differences [9223372036854775807 /a /b 65 /A /B] >> >>",
    )
    .expect("valid dictionary");
    let (_, differences) = read_encoding(&dict);
    assert_eq!(differences.len(), 2);
    assert_eq!(differences.get(&65).map(String::as_str), Some("A"));
    assert_eq!(differences.get(&66).map(String::as_str), Some("B"));
}
