#![allow(clippy::expect_used, reason = "constructs valid test streams")]

use std::io::Write;

use flate2::{Compression, write::ZlibEncoder};

use super::{Stop, WINDOW, decode};

const STORED: &[u8] = b"\x01\x03\x00\xfc\xffabc";
const ZLIB: &[u8] = b"\x78\x01\x01\x03\x00\xfc\xffabc\x02\x4d\x01\x27";

fn collect(input: &[u8]) -> (Result<(), Stop>, Vec<u8>) {
    let mut decoded = Vec::new();
    let result = decode(input, &mut |bytes| {
        decoded.extend_from_slice(bytes);
        Ok(())
    });
    (result, decoded)
}

#[test]
fn decodes_stored_fixed_and_dynamic_blocks() {
    assert_eq!(collect(STORED), (Ok(()), b"abc".to_vec()));
    assert_eq!(collect(ZLIB), (Ok(()), b"abc".to_vec()));

    // Independent zlib output using fixed and dynamic codes respectively.
    let fixed = b"\x0b\x70\x71\x53\x08\x80\x60\x00";
    assert_eq!(collect(fixed), (Ok(()), b"PDF PDF PDF".to_vec()));
    let dynamic = b"\xed\xca\xdb\x15\x40\x30\x14\x05\xd1\x56\x4e\x05\x7a\x22\x82\x78\
        \x5d\x22\xf1\xaa\x9e\xa5\x0d\xf3\x39\x6b\x76\xea\xbc\xd6\x1c\xdc\xa0\x2a\
        \xda\x31\xab\xb1\x53\x7d\x9e\x96\x4d\xb6\xfb\xa8\xf4\xee\xb1\xbc\x2f\xd5\
        \xd6\x16\x5f\x81\xc1\x60\x30\x18\x0c\x06\x83\xc1\x3f\xc6\x0f";
    assert_eq!(
        collect(dynamic),
        (
            Ok(()),
            b"the quick brown fox jumps over the lazy dog. ".repeat(64)
        ),
    );
}

#[test]
fn truncated_streams_and_bad_trailers_keep_the_decoded_prefix() {
    assert_eq!(
        collect(&STORED[..STORED.len() - 1]),
        (Err(Stop::Irregular), b"ab".to_vec()),
    );
    assert_eq!(
        collect(&ZLIB[..ZLIB.len() - 1]),
        (Err(Stop::Irregular), b"abc".to_vec()),
    );
    let mut bad_checksum = ZLIB.to_vec();
    *bad_checksum.last_mut().expect("checksum byte") ^= 1;
    assert_eq!(
        collect(&bad_checksum),
        (Err(Stop::Irregular), b"abc".to_vec())
    );
    assert_eq!(collect(&[0x07]), (Err(Stop::Irregular), Vec::new()));

    let mut trailing = ZLIB.to_vec();
    trailing.extend_from_slice(b"\nendstream");
    assert_eq!(collect(&trailing), (Ok(()), b"abc".to_vec()));
}

#[test]
fn meters_zlib_across_windows_and_stops_when_a_chunk_is_refused() {
    let data: Vec<u8> = (0..2_700)
        .flat_map(|line| format!("BT ({line}) Tj ET\n").into_bytes())
        .collect();
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&data).expect("encode letterhead content");
    let compressed = encoder.finish().expect("zlib trailer");

    assert_eq!(collect(&compressed), (Ok(()), data));
    let mut chunks = 0;
    assert_eq!(
        decode(&compressed, &mut |chunk| {
            chunks += 1;
            assert_eq!(chunk.len(), WINDOW);
            Err(Stop::Exceeded)
        }),
        Err(Stop::Exceeded),
    );
    assert_eq!(chunks, 1);
}
