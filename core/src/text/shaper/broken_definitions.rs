//! Fonts whose `GDEF` table calls letters marks, which would lose their width.

#[cfg(test)]
use crate::fonts::sfnt::layout::GlyphDefinitions;
#[cfg(test)]
use crate::fonts::sfnt::{FontRef, Tag};

/// The lengths of `GDEF`, `GSUB` and `GPOS`, by which HarfBuzz and HarfRust
/// recognize these fonts. In Times New Roman Italic, the quotation mark is a
/// mark, and in the others phonetic symbols and other letters are.
#[rustfmt::skip]
const FONTS: [[usize; 3]; 40] = [
    // Times New Roman Italic and Bold Italic: Windows 7, OS X 10.11.
    [442, 2874, 42038], [430, 2874, 40662], [442, 2874, 39116], [430, 2874, 39374],
    [490, 3046, 41638], [478, 3046, 41902],
    // Tahoma and Tahoma Bold: Windows 8 to 10, OS X 10.9.
    [898, 12554, 46470], [910, 12566, 47732], [928, 23298, 59332], [940, 23310, 60732],
    [964, 23836, 60072], [976, 23832, 61456], [994, 24474, 60336], [1006, 24470, 61740],
    [1006, 24576, 61346], [1018, 24572, 62828], [1006, 24576, 61352], [1018, 24572, 62834],
    [832, 7324, 47162], [844, 7302, 45474],
    // Microsoft Himalaya: Windows 7 to 8.1.
    [180, 13054, 7254], [192, 12638, 7254], [192, 12690, 7254],
    // Cantarell 0.0.21.
    [188, 248, 3852], [188, 264, 3426],
    // Padauk 2.5 to 3.0.
    [1058, 47032, 11818], [1046, 47030, 12600], [1058, 71796, 16770], [1046, 71790, 17862],
    [1046, 71788, 17112], [1058, 71794, 17514], [1330, 109_904, 57938], [1330, 109_904, 58972],
    [1004, 59092, 14836],
    // Courier New and Courier New Bold: macOS 15, Windows 8.1 and 10.
    [588, 5078, 14418], [588, 5078, 14238], [894, 17162, 33960], [894, 17154, 34472],
    [816, 7868, 17052], [816, 7868, 17138],
];

/// Whether to shape text as if the font had no `GDEF` table.
pub(super) fn are_broken(gdef: usize, gsub: usize, gpos: usize) -> bool {
    FONTS.contains(&[gdef, gsub, gpos])
}

/// The `GDEF` table of `font`, unless it is broken.
#[cfg(test)]
pub(super) fn read<'a>(font: &FontRef<'a>) -> Option<GlyphDefinitions<'a>> {
    let length = |tag| font.table_data(Tag::new(tag)).map_or(0, <[u8]>::len);
    let broken = are_broken(length(b"GDEF"), length(b"GSUB"), length(b"GPOS"));
    font.gdef().ok().filter(|_| !broken)
}
