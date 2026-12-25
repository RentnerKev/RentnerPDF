use super::{Number, is_structural};
use crate::pdf::syntax::object::Dict;
use crate::pdf::writer::{Chunk, Ref, Settings};

#[test]
fn numbers_keep_their_digits() {
    for (value, text) in [
        (0.1, "0.1"),
        (-12.0, "-12"),
        (595.2756, "595.2756"),
        (123_456_789.123_456, "123456789.123456"),
        (1e21, "1000000000000000000000"),
        (0.000_000_1, "0.0000001"),
    ] {
        let mut chunk = Chunk::with_settings(Settings { pretty: false });
        chunk.indirect(Ref::new(1)).primitive(Number(value));
        assert_eq!(
            chunk.as_bytes(),
            format!("1 0 obj\n{text}\nendobj\n").as_bytes()
        );
    }
}

#[test]
fn resources_and_actions_are_no_document_structure() {
    for (source, structural) in [
        (
            &b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"[..],
            false,
        ),
        (b"<</S/URI/URI(https://example.test)>>", false),
        (b"<</Type/OCG/Name(Layer)>>", false),
        (b"<</FunctionType 2/N 1>>", false),
        (b"<</FT 4 0 R/T 5 0 R/Type 6 0 R>>", false),
        (b"<</Type/Page/Parent 2 0 R>>", true),
        (b"<</Subtype/Link/Rect[0 0 1 1]>>", true),
        (b"<</T(name)/Kids[4 0 R]>>", true),
        (b"<</FT/Tx>>", true),
    ] {
        let dict = Dict::from_bytes(source);
        assert_eq!(
            dict.as_ref().map(is_structural),
            Some(structural),
            "{}",
            String::from_utf8_lossy(source)
        );
    }
}
