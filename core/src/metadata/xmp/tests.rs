use super::{is_ncname, is_uri};

#[test]
fn names_and_uris() {
    for name in ["archive", "recordId", "_x", "a-b.c1", "Ärger"] {
        assert!(is_ncname(name), "{name}");
    }
    for name in ["", "1a", "a:b", "a b", "-a"] {
        assert!(!is_ncname(name), "{name}");
    }
    for uri in [
        "https://example.com/ns/archive/1.0/",
        "urn:example:archive#",
        "http://example.com/ns#",
    ] {
        assert!(is_uri(uri), "{uri}");
    }
    for uri in [
        "",
        "archive",
        ":x",
        "1http://x",
        "https://a b",
        "https:",
        "x:<y>",
    ] {
        assert!(!is_uri(uri), "{uri}");
    }
}
