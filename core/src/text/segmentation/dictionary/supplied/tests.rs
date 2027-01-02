//! The files of a host give the same breaks as the built-in dictionaries.

#![allow(clippy::unwrap_used, reason = "test code asserts invariants")]

use ::brotli::enc::BrotliEncoderParams;

use super::*;

const SAMPLES: [(Script, &[u8], &str); 4] = [
    (
        Script::Thai,
        include_bytes!("../../dictionaries/th.trie"),
        "ภาษาไทยภาษาไทย",
    ),
    (
        Script::Lao,
        include_bytes!("../../dictionaries/lo.trie"),
        "ພາສາລາວເປັນພາສາທາງການຂອງລາວ",
    ),
    (
        Script::Khmer,
        include_bytes!("../../dictionaries/km.trie"),
        "ភាសាខ្មែរជាភាសាផ្លូវការនៃប្រទេសកម្ពុជា",
    ),
    (
        Script::Myanmar,
        include_bytes!("../../dictionaries/my.trie"),
        "မြန်မာစာမြန်မာစကားမြန်မာနိုင်ငံ",
    ),
];

fn file(length: u32, dictionary: &[u8]) -> Vec<u8> {
    let mut file = length.to_le_bytes().to_vec();
    let params = BrotliEncoderParams {
        quality: 5,
        ..BrotliEncoderParams::default()
    };
    ::brotli::BrotliCompress(&mut &*dictionary, &mut file, &params).unwrap();
    file
}

fn breaks(dictionary: &Dictionary<'_>, text: &str) -> Vec<usize> {
    let mut breaks = Vec::new();
    dictionary.segment(text, 0, &mut breaks);
    breaks
}

#[test]
fn supplied_dictionaries_break_like_the_built_in_ones() {
    let supplied = Supplied::new();
    for (slot, (script, bytes, text)) in SAMPLES.into_iter().enumerate() {
        assert!(supplied.get(script).is_none());
        assert_eq!(supplied.missing.load(Ordering::Relaxed), 1 << slot);
        assert_eq!(supplied.check().unwrap_err().code(), ErrorCode::Internal);

        let packed = file(bytes.len() as u32, bytes);
        supplied.supply(slot as u32, &packed).unwrap();
        // Another document can ask for the same file.
        supplied.supply(slot as u32, &packed).unwrap();
        supplied.missing.store(0, Ordering::Relaxed);

        let found = breaks(&supplied.get(script).unwrap(), text);
        assert_eq!(found, breaks(&Dictionary::parse(bytes).unwrap(), text));
        assert!(found.len() > 1, "{text}");
        supplied.check().unwrap();
    }
}

#[test]
fn text_without_a_dictionary_is_not_missing_one() {
    let supplied = Supplied::new();
    assert!(supplied.get(Script::Other).is_none());
    supplied.check().unwrap();
}

#[test]
fn other_files_are_refused() {
    let supplied = Supplied::new();
    let (_, thai, _) = SAMPLES[0];
    let length = thai.len() as u32;
    let packed = file(length, thai);
    for (slot, file) in [
        (0, &b""[..]),
        (0, b"<!doctype html><title>Not found</title>"),
        (0, &packed[..packed.len() / 2]),
        (0, &file(length - 1, thai)),
        (0, &file(MAX_BYTES as u32 + 1, &vec![0; MAX_BYTES + 1])),
        // An alphabet longer than the file.
        (0, &file(3, &[9, 1, 2])),
        // A range that ends before it starts, and more keys than a byte has.
        (0, &file(6, &[1, 2, 0, 1, 0, 0])),
        (0, &file(6, &[1, 0, 0, 1, 1, 0])),
        (Script::WITH_DICTIONARY as u32, &packed),
    ] {
        assert!(
            supplied.supply(slot, file).is_none(),
            "{} bytes",
            file.len()
        );
    }
    assert!(supplied.get(Script::Thai).is_none());
}
