//! The static dictionary of Brotli: words of 4 to 24 bytes and 121 ways to
//! change them.

use crate::deflate::Invalid;

/// All words, sorted by length.
static WORDS: &[u8; 122_784] = include_bytes!("../../assets/brotli/dictionary.bin");

/// The words of the shortest length.
const MIN_LENGTH: usize = 4;

/// The number of words of each length from 4 to 24, as a power of two.
const COUNT_BITS: [u8; 21] = [
    10, 10, 11, 11, 10, 10, 10, 10, 10, 9, 9, 8, 7, 7, 8, 7, 7, 6, 6, 5, 5,
];

/// What the transforms put before and after a word, separated by zeros.
const AFFIXES: &str = "\0 \0 the \0s \0 of \0 and \0, \0 in \0 to \0e \0\"\0.\0\">\0\n\0]\0 for \0 a \
    \0 that \0. \0 with \0'\0 from \0 by \0. The \0 on \0 as \0 is \0ing \0\n\t\0:\0ed \0(\0 at \
    \0ly \0=\"\0.com/\0 of the \0. This \0,\0 not \0er \0al \0='\0ful \0ive \0less \0est \0ize \
    \0\u{a0}\0ous ";

/// An edit that leaves out the last `n` bytes has the number `n`.
const OMIT_LAST: std::ops::RangeInclusive<u8> = 1..=9;
const UPPERCASE_FIRST: u8 = 10;
const UPPERCASE_ALL: u8 = 11;
/// An edit that leaves out the first `n` bytes has this number plus `n`.
const OMIT_FIRST: u8 = 11;

/// The affix before the word, the edit of the word, and the affix after it.
#[rustfmt::skip]
const TRANSFORMS: [[u8; 3]; 121] = [
    [0, 0, 0], [0, 0, 1], [1, 0, 1], [0, 12, 0], [0, 10, 1], [0, 0, 2], [1, 0, 0], [3, 0, 1],
    [0, 0, 4], [0, 10, 0], [0, 0, 5], [0, 13, 0], [0, 1, 0], [6, 0, 1], [0, 0, 6], [1, 10, 1],
    [0, 0, 7], [0, 0, 8], [9, 0, 1], [0, 0, 10], [0, 0, 11], [0, 0, 12], [0, 0, 13], [0, 3, 0],
    [0, 0, 14], [0, 0, 15], [0, 14, 0], [0, 2, 0], [0, 0, 16], [0, 0, 17], [1, 10, 0],
    [0, 0, 18], [11, 0, 0], [1, 0, 6], [0, 15, 0], [0, 0, 19], [0, 0, 20], [0, 0, 21],
    [0, 0, 22], [0, 16, 0], [0, 17, 0], [2, 0, 0], [0, 4, 0], [0, 0, 23], [0, 11, 0],
    [0, 0, 24], [0, 0, 25], [0, 0, 26], [0, 7, 0], [0, 1, 27], [0, 0, 28], [0, 0, 29],
    [1, 0, 18], [0, 0, 30], [0, 20, 0], [0, 18, 0], [0, 6, 0], [0, 0, 31], [0, 10, 6],
    [0, 8, 0], [0, 0, 32], [0, 0, 33], [2, 0, 4], [0, 5, 0], [0, 9, 0], [1, 10, 6], [0, 10, 10],
    [11, 0, 31], [0, 11, 1], [0, 10, 12], [0, 0, 34], [1, 0, 11], [35, 0, 0], [2, 0, 36],
    [0, 10, 20], [0, 0, 37], [0, 0, 38], [11, 0, 1], [0, 10, 31], [0, 10, 11], [0, 0, 39],
    [1, 0, 34], [0, 0, 40], [1, 11, 1], [0, 0, 41], [1, 11, 0], [0, 0, 42], [0, 11, 10],
    [0, 10, 18], [1, 0, 31], [0, 0, 43], [1, 10, 18], [0, 0, 44], [0, 0, 45], [0, 11, 20],
    [0, 0, 46], [1, 10, 11], [0, 11, 12], [1, 0, 42], [0, 10, 38], [0, 0, 47], [0, 11, 11],
    [48, 0, 0], [1, 0, 38], [0, 10, 34], [0, 11, 34], [0, 0, 49], [0, 11, 6], [0, 10, 42],
    [1, 10, 38], [1, 11, 34], [1, 11, 6], [0, 11, 38], [0, 11, 31], [0, 11, 18], [1, 11, 11],
    [0, 11, 42], [1, 11, 18], [1, 10, 34], [1, 11, 42], [1, 10, 42],
];

/// Adds the word of `length` bytes that `id` selects, which also names its
/// transform.
pub(super) fn append(output: &mut Vec<u8>, id: usize, length: usize) -> Result<(), Invalid> {
    let class = length.checked_sub(MIN_LENGTH).ok_or(Invalid)?;
    let count_bits = *COUNT_BITS.get(class).ok_or(Invalid)?;
    let &[before, edit, after] = TRANSFORMS.get(id >> count_bits).ok_or(Invalid)?;
    let first: usize = (MIN_LENGTH..length)
        .zip(COUNT_BITS)
        .map(|(length, bits)| length << bits)
        .sum();
    let start = first + (id & ((1 << count_bits) - 1)) * length;
    let word = WORDS.get(start..start + length).ok_or(Invalid)?;

    output.extend_from_slice(affix(before));
    let start = output.len();
    let (skip, keep) = match edit {
        edit if OMIT_LAST.contains(&edit) => (0, length.saturating_sub(usize::from(edit))),
        edit if edit > OMIT_FIRST => (usize::from(edit - OMIT_FIRST).min(length), length),
        _ => (0, length),
    };
    output.extend_from_slice(word.get(skip..keep).unwrap_or_default());
    match edit {
        UPPERCASE_FIRST => {
            uppercase(&mut output[start..]);
        }
        UPPERCASE_ALL => {
            let mut rest = &mut output[start..];
            while !rest.is_empty() {
                let width = uppercase(rest).min(rest.len());
                rest = &mut rest[width..];
            }
        }
        _ => {}
    }
    output.extend_from_slice(affix(after));
    Ok(())
}

fn affix(index: u8) -> &'static [u8] {
    AFFIXES
        .split('\0')
        .nth(usize::from(index))
        .unwrap_or_default()
        .as_bytes()
}

/// Changes the first character the way Brotli defines it, which only fits
/// the Latin, Greek and Cyrillic letters, and returns its length.
fn uppercase(text: &mut [u8]) -> usize {
    match text {
        [first, ..] if *first < 0xc0 => {
            first.make_ascii_uppercase();
            1
        }
        [first, rest @ ..] if *first < 0xe0 => {
            if let Some(second) = rest.first_mut() {
                *second ^= 32;
            }
            2
        }
        [_, rest @ ..] => {
            if let Some(third) = rest.get_mut(1) {
                *third ^= 5;
            }
            3
        }
        [] => 0,
    }
}
