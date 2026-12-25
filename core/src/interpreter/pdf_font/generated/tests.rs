use super::SortedMap;

static NAMES: SortedMap<&'static str, u8> = SortedMap::by_name(&[("A", 1), ("AE", 2), ("a", 3)]);

#[test]
fn finds_present_keys_only() {
    assert_eq!(NAMES.get("AE"), Some(&2));
    assert_eq!(NAMES.get("a"), Some(&3));
    assert_eq!(NAMES.get("B"), None);
    assert_eq!(NAMES.get(""), None);
}
