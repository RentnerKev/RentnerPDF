#![allow(clippy::expect_used, reason = "test code asserts invariants")]

use std::path::PathBuf;

use super::{UnpackError, WebFont};
use crate::fonts::sfnt::read::field;

/// Web fonts in `fixtures/fonts/web` and the fonts they were made from.
const FONTS: [(&str, &str); 6] = [
    ("NotoSansHebrew-Regular.woff2", "NotoSansHebrew-Regular.ttf"),
    (
        "OpenSans-Variable-Subset.woff2",
        "OpenSans-Variable-Subset.ttf",
    ),
    ("NotoSansSC-Subset.woff2", "NotoSansSC-Subset.otf"),
    (
        "cantarell_vf_trimmed.woff2",
        "fontations/cantarell_vf_trimmed.ttf",
    ),
    (
        "glyf_components-stored.woff2",
        "fontations/glyf_components.ttf",
    ),
    ("NotoSansHebrew-Regular.woff", "NotoSansHebrew-Regular.ttf"),
];

fn font(path: &str) -> Vec<u8> {
    let fonts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures/fonts");
    std::fs::read(fonts.join(path)).expect("font file")
}

fn unpack(data: &[u8], limit: usize) -> Result<Vec<u8>, UnpackError> {
    WebFont::of(data).expect("a web font").unpack(data, limit)
}

/// The tables of a font file by tag. Bits that packing changes are cleared:
/// the checksum of the file and the flag for lossless packing.
fn tables(font: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut tables: Vec<_> = (0..usize::from(field::<u16>(font, 4)))
        .map(|index| {
            let record = &font[12 + index * 16..][..16];
            let start = field::<u32>(record, 8) as usize;
            let mut table = font[start..][..field::<u32>(record, 12) as usize].to_vec();
            if record.starts_with(b"head") {
                table[8..12].fill(0);
                table[16] &= !0x08;
            }
            (*record.first_chunk().expect("a tag"), table)
        })
        .filter(|(tag, _)| tag != b"DSIG")
        .collect();
    tables.sort();
    tables
}

#[test]
fn the_unpacked_fonts_have_the_tables_of_the_originals() {
    for (packed, original) in FONTS {
        let unpacked = unpack(&font(&format!("web/{packed}")), usize::MAX).expect("unpacks");
        let (unpacked, original) = (tables(&unpacked), tables(&font(original)));
        assert_eq!(unpacked.len(), original.len(), "{packed}");
        for ((tag, table), (expected_tag, expected)) in unpacked.iter().zip(&original) {
            assert_eq!(tag, expected_tag, "{packed}");
            assert!(table == expected, "{packed}: {}", tag.escape_ascii());
        }
    }
}

#[test]
fn other_files_are_no_web_fonts() {
    assert_eq!(WebFont::of(&font("NotoSansHebrew-Regular.ttf")), None);
    assert_eq!(WebFont::of(b"wOF"), None);
    assert_eq!(WebFont::of(b"wOF2"), Some(WebFont::Woff2));
}

#[test]
fn the_unpacked_size_is_limited() {
    for (packed, _) in FONTS {
        let data = font(&format!("web/{packed}"));
        let size = unpack(&data, usize::MAX).expect("unpacks").len();
        for limit in [size / 2, size - 1] {
            assert!(matches!(
                unpack(&data, limit),
                Err(UnpackError::TooLarge(_))
            ));
        }
        // The size that a file says can be larger than the font.
        assert!(unpack(&data, size + 1024).is_ok());
    }
    // A table that says it has 4 GiB.
    let mut woff = font("web/NotoSansHebrew-Regular.woff");
    woff[44 + 12..][..4].fill(0xff);
    assert!(matches!(
        unpack(&woff, 64 << 20),
        Err(UnpackError::TooLarge(size)) if size > u64::from(u32::MAX)
    ));
}

#[test]
fn cut_files_are_damaged() {
    for (packed, _) in FONTS {
        let data = font(&format!("web/{packed}"));
        let step = data.len().div_ceil(500);
        for end in (12..data.len() - 4).step_by(step) {
            let mut cut = data[..end].to_vec();
            assert_eq!(unpack(&cut, 1 << 20), Err(UnpackError::Damaged));
            // With the right length, the tables are what is missing.
            cut[8..12].copy_from_slice(&(end as u32).to_be_bytes());
            assert_eq!(unpack(&cut, 1 << 20), Err(UnpackError::Damaged));
        }
    }
}

/// A small WOFF file must not take as long as a large one.
#[test]
fn tables_cannot_share_their_bytes() {
    let mut data = font("web/NotoSansHebrew-Regular.woff");
    assert!(unpack(&data, 1 << 20).is_ok());
    let largest = (0..usize::from(field::<u16>(&data, 12)))
        .map(|index| 44 + index * 20)
        .max_by_key(|&record| field::<u32>(&data, record + 8))
        .expect("a table");
    let place: Vec<u8> = data[largest + 4..largest + 16].to_vec();
    for index in 0..usize::from(field::<u16>(&data, 12)) {
        data[44 + index * 20 + 4..][..12].copy_from_slice(&place);
    }
    assert_eq!(unpack(&data, 1 << 24), Err(UnpackError::Damaged));
}

#[test]
fn changed_bytes_never_give_more_than_the_limit() {
    const LIMIT: usize = 1 << 16;
    for packed in ["glyf_components-stored.woff2", "cantarell_vf_trimmed.woff2"] {
        let data = font(&format!("web/{packed}"));
        for index in 4..data.len() {
            for change in [0x01, 0x80, 0xff] {
                let mut data = data.clone();
                data[index] ^= change;
                if let Ok(font) = unpack(&data, LIMIT) {
                    assert!(font.len() <= LIMIT);
                }
            }
        }
    }
}

mod containers;
