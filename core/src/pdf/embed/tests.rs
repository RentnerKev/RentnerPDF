use super::*;

#[test]
fn mime_types() {
    for valid in [
        "text/plain",
        "application/pdf",
        "application/octet-stream",
        "image/svg+xml",
    ] {
        assert!(valid_mime_type(valid), "{valid}");
    }
    for invalid in [
        "",
        "text",
        "text/",
        "/plain",
        "a/b/c",
        "text/pl ain",
        "te\u{e4}/x",
    ] {
        assert!(!valid_mime_type(invalid), "{invalid}");
    }
}
