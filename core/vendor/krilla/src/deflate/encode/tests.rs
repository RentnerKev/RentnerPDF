use core::convert::Infallible;

use super::{zlib, ZlibEncoder, MAX_BLOCK, WINDOW};

fn roundtrip(input: &[u8], compressed: &[u8]) {
    let mut decoded = Vec::new();
    let remaining = super::super::inflate_pdf(compressed, |bytes| {
        decoded.extend_from_slice(bytes);
        Ok::<(), Infallible>(())
    });
    assert!(matches!(remaining, Ok(rest) if rest.is_empty()));
    assert_eq!(decoded, input);
}

fn streamed(input: &[u8], chunk: usize) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new();
    for bytes in input.chunks(chunk) {
        encoder.write(bytes);
    }
    encoder.finish()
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

    assert_eq!(streamed(&input, 31), encoded);
    roundtrip(&input, &encoded);
}

#[test]
fn text_search_is_independent_of_streaming_chunk_boundaries() {
    let input: Vec<u8> = (0..4096)
        .flat_map(|row| format!("q\nBT /F1 14 Tf (Table row {row}) Tj ET\nQ\n").into_bytes())
        .collect();
    let encoded = zlib(&input);
    roundtrip(&input, &encoded);
    for chunk in [1, 255, 257, WINDOW - 1, MAX_BLOCK + 1] {
        assert_eq!(streamed(&input, chunk), encoded);
    }
}

#[test]
fn binary_raster_matches_survive_block_and_chunk_boundaries() {
    let mut input = Vec::with_capacity(512 * 512 * 4);
    for y in 0..512 {
        for x in 0..512 {
            let blue = (x ^ y) as u8;
            let alpha = if x < 320 { 255 } else { blue };
            input.extend_from_slice(&[(x / 8) as u8, (y / 8) as u8, blue, alpha]);
        }
    }

    let encoded = zlib(&input);
    roundtrip(&input, &encoded);
    assert_eq!(streamed(&input, 617), encoded);
}

#[test]
fn periodic_blocks_resume_search_with_the_retained_history() {
    let motif = "Öfters gehe ich Eis essen. 羽田空港. สวัสดีค่ะ!\n".as_bytes();
    let mut input = motif.repeat((MAX_BLOCK * 3).div_ceil(motif.len()));
    input.truncate(MAX_BLOCK * 3);
    input.extend(b"Ordinary stream data follows the periodic blocks.\n");
    input.extend_from_within(MAX_BLOCK * 3 - WINDOW..MAX_BLOCK * 3);

    let encoded = zlib(&input);
    roundtrip(&input, &encoded);
    for chunk in [1, 17, 256, MAX_BLOCK + 1] {
        assert_eq!(streamed(&input, chunk), encoded);
    }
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
