use super::decode_base64;

#[test]
fn base64_data_url_alphabets_padding_and_whitespace() {
    for (encoded, expected) in [
        (b" Zg \r\n= \t=".as_slice(), b"f".as_slice()),
        (b"Zg====", b"f"),
        (b"/w=", b"\xff"),
        (b"/w", b"\xff"),
        (b"_w====", b"\xff"),
        (b"+/8=", b"\xfb\xff"),
        (b"-_8=", b"\xfb\xff"),
        (b"QUJDREVG", b"ABCDEF"),
        (b"QU JD RE VG", b"ABCDEF"),
        (b"QUJD /w = =", b"ABC\xff"),
        (b"QUJD -_8=\n", b"ABC\xfb\xff"),
    ] {
        assert_eq!(decode_base64(encoded).as_deref(), Some(expected));
    }

    for encoded in [
        b"Z".as_slice(),
        b"Zh==",
        b"Zw=0",
        b"+_8=",
        b"/w===",
        b"+/_-",
        b"QUJD=/w==",
        b"QUJD \xff",
    ] {
        assert_eq!(decode_base64(encoded), None, "{encoded:?}");
    }
}
