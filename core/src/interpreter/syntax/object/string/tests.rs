use crate::interpreter::syntax::object::String;
use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::reader::ReaderExt;

#[test]
fn display() {
    let normal = Reader::new(b"(Hello)")
        .read_without_context::<String<'_>>()
        .unwrap();
    let binary = Reader::new(b"<00FF>")
        .read_without_context::<String<'_>>()
        .unwrap();

    assert_eq!(format!("{normal}"), "\"Hello\"");
    assert_eq!(format!("{binary}"), "[0, 255]");
}

#[test]
fn hex_string_empty() {
    assert_eq!(
        Reader::new(b"<>")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b""
    );
}

#[test]
fn hex_string_1() {
    assert_eq!(
        Reader::new(b"<00010203>")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        &[0x00, 0x01, 0x02, 0x03]
    );
}

#[test]
fn hex_string_2() {
    assert_eq!(
        Reader::new(b"<000102034>")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        &[0x00, 0x01, 0x02, 0x03, 0x40]
    );
}

#[test]
fn hex_string_trailing_1() {
    assert_eq!(
        Reader::new(b"<000102034>dfgfg4")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        &[0x00, 0x01, 0x02, 0x03, 0x40]
    );
}

#[test]
fn hex_string_trailing_2() {
    assert_eq!(
        Reader::new(b"<1  3 4>dfgfg4")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        &[0x13, 0x40]
    );
}

#[test]
fn hex_string_trailing_3() {
    assert_eq!(
        Reader::new(b"<1>dfgfg4")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        &[0x10]
    );
}

#[test]
fn hex_string_invalid_1() {
    assert!(
        Reader::new(b"<")
            .read_without_context::<String<'_>>()
            .is_none()
    );
}

#[test]
fn hex_string_invalid_2() {
    assert!(
        Reader::new(b"34AD")
            .read_without_context::<String<'_>>()
            .is_none()
    );
}

#[test]
fn literal_string_empty() {
    assert_eq!(
        Reader::new(b"()")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b""
    );
}

#[test]
fn literal_string_1() {
    assert_eq!(
        Reader::new(b"(Hi there.)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"Hi there."
    );
}

#[test]
fn literal_string_2() {
    assert_eq!(
        Reader::new(b"(Hi \\777)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"Hi \xFF"
    );
}

#[test]
fn literal_string_octal_escapes() {
    // One to three digits; high-order overflow is ignored.
    assert_eq!(
        Reader::new(b"(\\0\\53\\0534\\400\\8)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"\x00\x2B\x2B4\x008"
    );
}

#[test]
fn decoded_strings_inline_and_on_the_heap() {
    // The inline variant takes no more space than the owned one did.
    assert!(size_of::<String<'_>>() <= size_of::<Vec<u8>>());

    for len in [0, 1, 14, 15, 16, 17, 40] {
        let bytes: Vec<u8> = (0..len).map(|i| i as u8 + 0xA0).collect();
        let hex: std::string::String = bytes.iter().map(|b| format!("{b:02X}")).collect();
        let literal = [&b"(\\n"[..], &bytes, b")"].concat();

        assert_eq!(
            Reader::new(format!("<{hex}>").as_bytes())
                .read_without_context::<String<'_>>()
                .unwrap()
                .as_bytes(),
            bytes
        );
        assert_eq!(
            Reader::new(&literal)
                .read_without_context::<String<'_>>()
                .unwrap()
                .as_bytes(),
            [&b"\n"[..], &bytes].concat()
        );
    }
}

#[test]
fn literal_string_3() {
    assert_eq!(
        Reader::new(b"(Hi ) there.)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"Hi "
    );
}

#[test]
fn literal_string_4() {
    assert_eq!(
        Reader::new(b"(Hi (()) there)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"Hi (()) there"
    );
}

#[test]
fn literal_string_5() {
    assert_eq!(
        Reader::new(b"(Hi \\()")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"Hi ("
    );
}

#[test]
fn literal_string_6() {
    assert_eq!(
        Reader::new(b"(Hi \\\nthere)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"Hi there"
    );
}

#[test]
fn literal_string_7() {
    assert_eq!(
        Reader::new(b"(Hi \\05354)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"Hi +54"
    );
}

#[test]
fn literal_string_8() {
    assert_eq!(
        Reader::new(b"(\\3)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"\x03"
    );
}

#[test]
fn literal_string_9() {
    assert_eq!(
        Reader::new(b"(\\36)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"\x1e"
    );
}

#[test]
fn literal_string_10() {
    assert_eq!(
        Reader::new(b"(\\36ab)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"\x1eab"
    );
}

#[test]
fn literal_string_11() {
    assert_eq!(
        Reader::new(b"(\\00Y)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"\0Y"
    );
}

#[test]
fn literal_string_12() {
    assert_eq!(
        Reader::new(b"(\\0Y)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"\0Y"
    );
}

#[test]
fn literal_string_eol() {
    let read = |data: &[u8]| {
        Reader::new(data)
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes()
            .to_vec()
    };

    assert_eq!(read(b"(a\n\nb)"), b"a\n\nb");
    assert_eq!(read(b"(a\r\n\r\nb)"), b"a\n\nb");
    assert_eq!(read(b"(a\r\rb)"), b"a\n\nb");
    assert_eq!(read(b"(a\\\n\nb)"), b"a\nb");
    assert_eq!(read(b"(a\\\r\n\r\nb)"), b"a\nb");
}

#[test]
fn literal_string_trailing() {
    assert_eq!(
        Reader::new(b"(Hi there.)abcde")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"Hi there."
    );
}

#[test]
fn literal_string_invalid() {
    assert_eq!(
        Reader::new(b"(Hi \\778)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"Hi \x3F8"
    );
}

#[test]
fn string_1() {
    assert_eq!(
        Reader::new(b"(Hi there.)")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        b"Hi there."
    );
}

#[test]
fn string_2() {
    assert_eq!(
        Reader::new(b"<00010203>")
            .read_without_context::<String<'_>>()
            .unwrap()
            .as_bytes(),
        &[0x00, 0x01, 0x02, 0x03]
    );
}
