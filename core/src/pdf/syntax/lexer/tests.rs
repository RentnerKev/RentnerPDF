use super::{Refusal, Span, next_scan_stop, starts_object_number};

#[test]
fn scan_stops_match_testing_every_position() {
    let samples: [&[u8]; 5] = [
        b"",
        b"12 0 obj <<\n/Type /Page>> endobj 7<<<a1b22<",
        b"<<<<<<99x9 ,0<<",
        b"\x00\xff<9<<0",
        b"abc",
    ];
    for data in samples {
        let mut expected = Vec::new();
        for position in 0..data.len() {
            let dictionary = data[position] == b'<' && data.get(position + 1) == Some(&b'<');
            if dictionary || starts_object_number(data, position) {
                expected.push(position);
            }
        }
        let mut actual = Vec::new();
        let mut position = 0;
        while position < data.len() {
            position = next_scan_stop(data, position);
            if position < data.len() {
                actual.push(position);
            }
            position += 1;
        }
        assert_eq!(actual, expected, "{data:?}");
    }
}

#[test]
fn dictionary_keys_keep_the_last_plain_or_escaped_spelling() {
    let data = b"<< /Ty#70e /Catalog /Unknown 0 /Type /Pages >>";
    let result =
        Span::new(data, 0, u64::MAX).dict(0, |key| (key == b"Type").then_some(b"Type".as_slice()));
    assert!(result.is_ok());
    let entries = result.map(|(entries, _)| entries).unwrap_or_default();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].key, b"Type");
    assert_eq!(&data[entries[0].start..entries[0].end], b"/Pages");
}

#[test]
fn copying_refuses_stream_headers_in_direct_object_spans() {
    for span in [b"<<>> stream\n".as_slice(), b"[<<>> % comment\rstream\r\n]"] {
        assert_eq!(
            Span::new(span, 0, u64::MAX).reject_direct_streams(),
            Err(Refusal::DirectStream)
        );
    }
}

#[test]
fn copying_accepts_references_and_stream_words_in_strings_or_comments() {
    let span = b"<< /Text (<<>> stream\n) /Reference 5 0 R % <<>> stream\r\n>>";
    assert_eq!(Span::new(span, 0, u64::MAX).reject_direct_streams(), Ok(()));
}
