use super::Reader;

#[test]
fn peek_bytes_rejects_overflowing_len() {
    let reader = Reader::new(b"abc");
    assert!(reader.peek_bytes(usize::MAX).is_none());
}
