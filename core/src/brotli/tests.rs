#![allow(clippy::expect_used, reason = "packs valid test streams")]

use std::io::Read as _;

use brotli::Decompressor;
use brotli::enc::BrotliEncoderParams;
use proptest::prelude::*;

use super::decompress;
use crate::test_support::proptest_config;

/// Streams of zlib's Brotli encoder in Node.js.
const EMPTY: &[u8] = b"\x3b";
const REPEATED: &[u8] = b"\x1b\x1a\x00\x00\xa4\x41\x88\x8c\xa0\x04\x19\x01\x64\x03";
const WORDS: &[u8] = b"\x1b\x36\x00\x00\x24\x00\x0a\x18\x61\x12\x1b\x49\x27\x4b\xa4\x45\x99\x06";

fn pack(data: &[u8], quality: i32, window: i32) -> Vec<u8> {
    let mut packed = Vec::new();
    let params = BrotliEncoderParams {
        quality,
        lgwin: window,
        ..BrotliEncoderParams::default()
    };
    brotli::BrotliCompress(&mut &*data, &mut packed, &params).expect("packs");
    packed
}

/// What the reference decoder makes of the stream, if that has `length` bytes.
fn reference(stream: &[u8], length: usize) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    Decompressor::new(stream, 4096)
        .take(length as u64 + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() == length).then_some(data)
}

#[test]
fn decodes_copies_and_words_of_the_dictionary() {
    let text = b"The time of the government, information and development";
    assert_eq!(decompress(EMPTY, 0), Some(Vec::new()));
    assert_eq!(
        decompress(REPEATED, 27),
        Some(b"PDF ".repeat(7)[..27].to_vec())
    );
    assert_eq!(decompress(WORDS, text.len()), Some(text.to_vec()));
}

#[test]
fn decodes_blocks_that_are_not_packed() {
    // An empty block with skipped bytes, three plain bytes, the empty end.
    let stream = b"\xac\x00xx\x10\x00\x08abc\x03";
    assert_eq!(decompress(stream, 3), Some(b"abc".to_vec()));
}

#[test]
fn refuses_another_length_and_cut_streams() {
    for length in [0, 26, 28, usize::MAX] {
        assert_eq!(decompress(REPEATED, length), None, "{length}");
    }
    for end in 0..REPEATED.len() {
        assert_eq!(decompress(&REPEATED[..end], 27), None, "{end}");
    }
    // Bytes after the end do not count, as in other decoders.
    let longer = [REPEATED, &[0]].concat();
    assert_eq!(decompress(&longer, 27), decompress(REPEATED, 27));
}

#[test]
fn a_short_stream_takes_no_memory_for_a_long_result() {
    // 16 MiB of zeros in a few bytes, claimed to be more than there is.
    let packed = pack(&vec![0; 1 << 24], 5, 22);
    assert!(packed.len() < 100);
    assert_eq!(decompress(&packed, usize::MAX), None);
    assert_eq!(
        decompress(&packed, 1 << 24).map(|data| data.len()),
        Some(1 << 24)
    );
}

#[test]
fn fonts_unpack_like_the_reference() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures/fonts");
    for name in ["NotoSansHebrew-Regular.ttf", "NotoSansSC-Subset.otf"] {
        let data = std::fs::read(root.join(name)).expect("font file");
        for (quality, window) in [(0, 10), (1, 22), (4, 16), (6, 18), (9, 24), (11, 22)] {
            let packed = pack(&data, quality, window);
            assert!(
                decompress(&packed, data.len()).as_ref() == Some(&data),
                "{name} with quality {quality}"
            );
        }
    }
}

/// Text with words of the dictionary, repeated parts and other bytes.
fn data() -> impl Strategy<Value = Vec<u8>> {
    let word = prop_oneof![
        "(the |The |of |information|DEVELOPMENT|größer |ü|\n)",
        "[a-z0-9 ]{1,12}",
        Just("<a href=\"http://www.".to_owned()),
    ];
    let part = prop_oneof![
        3 => prop::collection::vec(word, 1..40).prop_map(|words| words.concat().into_bytes()),
        1 => prop::collection::vec(any::<u8>(), 1..200),
        1 => (any::<u8>(), 1_usize..4000).prop_map(|(byte, count)| vec![byte; count]),
    ];
    prop::collection::vec(part, 0..8).prop_map(|parts| parts.concat())
}

proptest! {
    #![proptest_config(proptest_config(64))]

    #[test]
    fn agrees_with_the_reference(
        data in data(),
        quality in 0..=11,
        window in 10..=24,
        changes in prop::collection::vec((any::<prop::sample::Index>(), 0_u8..8), 0..3),
    ) {
        let packed = pack(&data, quality, window);
        let unpacked = decompress(&packed, data.len());
        prop_assert_eq!(unpacked.as_ref(), Some(&data));

        let mut damaged = packed;
        for (index, bit) in changes {
            let index = index.index(damaged.len());
            damaged[index] ^= 1 << bit;
        }
        prop_assert_eq!(decompress(&damaged, data.len()), reference(&damaged, data.len()));
    }
}
