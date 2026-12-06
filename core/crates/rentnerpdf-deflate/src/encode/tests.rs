use core::convert::Infallible;

use super::{MAX_BLOCK, WINDOW, ZlibEncoder, zlib};

fn roundtrip(input: &[u8], compressed: &[u8]) {
    let mut decoded = Vec::new();
    let remaining = crate::inflate_pdf(compressed, |bytes| {
        decoded.extend_from_slice(bytes);
        Ok::<(), Infallible>(())
    });
    assert!(matches!(remaining, Ok(rest) if rest.is_empty()));
    assert_eq!(decoded, input);
}

#[test]
fn emits_fixed_and_dynamic_blocks() {
    let empty = zlib(&[]);
    assert_eq!(empty, [0x78, 0x9c, 3, 0, 0, 0, 0, 1]);
    roundtrip(&[], &empty);
    assert_eq!(ZlibEncoder::new().finish(), empty);

    let small = b"q\nQ\n";
    let compressed = zlib(small);
    assert_eq!((compressed[2] >> 1) & 3, 1);
    roundtrip(small, &compressed);

    let repeated = b"q\n1 0 0 1 32 64 cm\nBT /F1 14 Tf (Text) Tj ET\nQ\n".repeat(4096);
    let compressed = zlib(&repeated);
    assert_eq!((compressed[2] >> 1) & 3, 2);
    // Keep at least the previous encoder's compression on a repeated PDF stream.
    assert!(compressed.len() <= 667);
    roundtrip(&repeated, &compressed);
}

#[test]
fn adler_checksum_matches_full_and_partial_groups() {
    let input = vec![255; 5_552 * 2 + 37];
    let encoded = zlib(&input);
    assert_eq!(
        encoded.last_chunk::<4>(),
        Some(&0xb4d3_5c01_u32.to_be_bytes())
    );

    let mut streaming = ZlibEncoder::new();
    for chunk in input.chunks(31) {
        streaming.write(chunk);
    }
    assert_eq!(streaming.finish(), encoded);
    roundtrip(&input, &encoded);
}

#[test]
fn stored_block_history_and_streaming_chunks() {
    let mut state = 0x2a97_3e51_u32;
    let mut input: Vec<u8> = (0..MAX_BLOCK)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect();
    let base = MAX_BLOCK - WINDOW;
    input.extend_from_within(base..base + 258);

    let compressed = zlib(&input);
    assert_eq!((compressed[2] >> 1) & 3, 0);
    // The second block can copy the entire suffix at distance 32768.
    assert!(compressed.len() < MAX_BLOCK + 20);
    roundtrip(&input, &compressed);

    for chunk in [1, 5552, WINDOW, MAX_BLOCK, input.len()] {
        let mut streaming = ZlibEncoder::new();
        streaming.write(&[]);
        for part in input.chunks(chunk) {
            streaming.write(part);
        }
        streaming.write(&[]);
        assert_eq!(streaming.finish(), compressed);
    }
}
