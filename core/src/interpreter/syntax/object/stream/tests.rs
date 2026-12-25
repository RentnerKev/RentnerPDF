use crate::interpreter::syntax::object::{ObjectIdentifier, Stream};
use crate::interpreter::syntax::pdf::Pdf;
use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::reader::{ReaderContext, ReaderExt};

#[test]
fn display() {
    let mut reader = Reader::new(b"<< /Length 3 >> stream\nabc\nendstream");
    let stream = reader
        .read_with_context::<Stream<'_>>(&ReaderContext::dummy())
        .unwrap();

    assert_eq!(format!("{stream}"), "Stream (len: 3)");
}

#[test]
fn stream() {
    let data = b"<< /Length 10 >> stream\nabcdefghij\nendstream";
    let mut r = Reader::new(data);
    let stream = r
        .read_with_context::<Stream<'_>>(&ReaderContext::dummy())
        .unwrap();

    assert_eq!(stream.data, b"abcdefghij");
}

#[test]
fn stream_fallback() {
    let data = b"<< /Length 999 >> stream\nabcdefghij\nendstream";
    let mut r = Reader::new(data);
    let stream = r
        .read_with_context::<Stream<'_>>(&ReaderContext::dummy())
        .unwrap();

    assert_eq!(stream.data, b"abcdefghij");
}

#[test]
fn stream_fallback_leaves_out_white_space() {
    for data in [
        &b"<< >> stream\r\n ab \n\0 endstream"[..],
        b"<< /Length 2 >> stream\n ab x endstream endstream",
        b"<< /Length -1 >> stream\r ab\nendstream",
    ] {
        let mut r = Reader::new(data);
        let stream = r
            .read_with_context::<Stream<'_>>(&ReaderContext::dummy())
            .unwrap();
        assert!(matches!(stream.data, b" ab" | b" ab x"), "{stream:?}");
    }
    let mut r = Reader::new(b"<< /Length 2 >> stream\nab endstrea");
    assert!(
        r.read_with_context::<Stream<'_>>(&ReaderContext::dummy())
            .is_none()
    );
    assert_eq!(r.offset(), 0);
}

#[test]
fn damaged_streams_are_searched_once() {
    const STREAMS: u32 = 2000;
    for tail in ["", "\nendstream\n"] {
        let mut data = "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
                            2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n"
            .to_owned();
        let mut table = format!("xref\n3 {STREAMS}\n");
        for id in 3..3 + STREAMS {
            table.push_str(&format!("{:010} 00000 n \n", data.len()));
            data.push_str(&format!(
                "{id} 0 obj\n<< /Length 9 >>\nstream\n{id}\nendobj\n"
            ));
        }
        data.push_str(tail);
        let (start, pages) = (data.len(), data.find("2 0 obj").unwrap());
        data.push_str(&format!(
            "{table}1 2\n{:010} 00000 n \n{pages:010} 00000 n \n\
                 trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n",
            data.find("1 0 obj").unwrap(),
            3 + STREAMS,
        ));
        let length = data.len();
        let pdf = Pdf::new(data.into_bytes()).unwrap();
        // Drawing reads a stream again for every use.
        for _ in 0..3 {
            for id in 3..3 + STREAMS {
                let stream = pdf.xref().get::<Stream<'_>>(ObjectIdentifier::new(id, 0));
                assert_eq!(stream.is_some(), !tail.is_empty());
                if let Some(stream) = stream {
                    assert!(stream.data.starts_with(format!("{id}\nendobj").as_bytes()));
                    assert!(stream.data.ends_with(b"\nendobj"));
                }
            }
        }
        let index = pdf.xref().imported().unwrap().xref();
        let searched = index.file(index.source()).unwrap().searched();
        assert!(searched <= length + 10, "{searched} of {length} bytes");
    }
}

#[test]
fn stream_with_external_file() {
    let data = b"<< /Length 3 /F (data.bin) >> stream\nabc\nendstream";
    let mut r = Reader::new(data);
    let stream = r
        .read_with_context::<Stream<'_>>(&ReaderContext::dummy())
        .unwrap();

    assert_eq!(stream.data, b"abc");
    assert!(
        stream
            .dict()
            .contains_key(crate::interpreter::syntax::object::dict::keys::F)
    );
    assert!(stream.decoded().is_err());
}

#[test]
fn inline_filter_abbreviation_still_decodes() {
    let mut r = Reader::new(b"<< /F /AHx >>");
    let dict = r
        .read_with_context::<crate::interpreter::syntax::object::Dict<'_>>(&ReaderContext::dummy())
        .unwrap();
    let stream = Stream::new(b"41>", dict);

    assert_eq!(stream.decoded().unwrap().as_ref(), b"A");
}
