#![allow(clippy::expect_used, reason = "test code asserts invariants")]

use super::{MAX_REQUEST_BYTES, PREVIEW_VERSION, PreviewRequest, WANTS_PDF, from_text};

fn request(flags: u8, scale: f32, rest: &[u8]) -> Vec<u8> {
    let mut bytes = PREVIEW_VERSION.to_le_bytes().to_vec();
    bytes.push(flags);
    bytes.extend_from_slice(&scale.to_le_bytes());
    bytes.extend_from_slice(rest);
    bytes
}

#[test]
fn reads_the_pages_and_the_known_content() {
    let mut rest = vec![2, 3];
    rest.extend_from_slice(&9_u64.to_le_bytes());
    rest.push(1);
    rest.extend_from_slice(&7_u64.to_le_bytes());
    rest.push(1);
    rest.extend_from_slice(&5_u128.to_le_bytes());
    rest.push(1);
    rest.extend_from_slice(&3_u64.to_le_bytes());
    rest.extend_from_slice(&[3, 4, 1, 0x80, 2]);
    let decoded = PreviewRequest::decode(&request(0, 2.0, &rest))
        .expect("valid")
        .expect("a draw list");
    assert_eq!((decoded.first_page, decoded.max_pages), (2, 3));
    assert_eq!(decoded.known_outline, 9);
    assert!(decoded.known_pages.contains(&7));
    assert!(decoded.known_resources.contains(&5));
    let mut glyphs: Vec<_> = decoded.known_glyphs[&3].iter().copied().collect();
    glyphs.sort_unstable();
    assert_eq!(glyphs, [4, 5, 261]);
}

#[test]
fn another_version_and_the_flag_ask_for_the_pdf() {
    let other = (PREVIEW_VERSION + 1).to_le_bytes();
    assert_eq!(PreviewRequest::decode(&other).expect("valid"), None);
    let flagged = request(WANTS_PDF, 0.0, &[]);
    assert_eq!(PreviewRequest::decode(&flagged).expect("valid"), None);
    let all = PreviewRequest::decode(&[]).expect("valid");
    assert_eq!(all, Some(PreviewRequest::default()));
}

#[test]
fn reads_base64url_text() {
    assert_eq!(from_text("").expect("valid"), [0_u8; 0]);
    assert_eq!(from_text("_w").expect("valid"), [255]);
    assert_eq!(from_text("AQI").expect("valid"), [1, 2]);
    assert_eq!(from_text("-_8Aq1c").expect("valid"), [251, 255, 0, 171, 87]);
    for text in ["A", "AAAAA", "AQ==", "A Q", "+/AA", "ü"] {
        assert!(from_text(text).is_err());
    }
}

#[test]
fn rejects_malformed_requests() {
    let empty = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    assert!(PreviewRequest::decode(&request(0, 1.0, &empty)).is_ok());
    for bytes in [
        vec![1],
        request(0, 1.0, &[]),
        request(0, f32::NAN, &empty),
        request(0, 64.0, &empty),
        request(0, 1.0, &[&empty[..], &[0]].concat()),
        request(0, 1.0, &[0xff; 24]),
        vec![0; MAX_REQUEST_BYTES + 1],
    ] {
        assert!(PreviewRequest::decode(&bytes).is_err());
    }
}

#[test]
fn a_shorter_document_gets_its_last_pages() {
    let request = PreviewRequest {
        first_page: 6,
        max_pages: 3,
        ..PreviewRequest::default()
    };
    assert_eq!(request.pages(20), 6..9);
    assert_eq!(request.pages(7), 6..7);
    assert_eq!(request.pages(5), 2..5);
    assert_eq!(request.pages(1), 0..1);
    assert_eq!(PreviewRequest::default().pages(4), 0..4);
}
