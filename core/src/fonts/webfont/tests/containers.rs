//! WOFF2 files put together in the tests: collections and broken directories.

use super::{UnpackError, unpack};

const HMTX: u8 = 3;
const NAME: u8 = 5;
const POST: u8 = 7;
const GLYF: u8 = 10;
const LOCA: u8 = 11;
/// The form of `glyf` and `loca` that is not the WOFF2 form.
const PLAIN: u8 = 3 << 6;

/// A file with these directory entries (and what follows them) and tables.
fn file(flavor: &[u8; 4], count: u16, directory: &[u8], tables: &[u8]) -> Vec<u8> {
    // Brotli: fills the first byte, one block that is not packed, the end.
    let header = ((tables.len() as u32 - 1) << 3 | 1 << 19).to_le_bytes();
    let stream = [&[0x0c], &header[..3], tables, &[0x03]].concat();
    let length = 48 + directory.len() + stream.len();
    let mut file = vec![0; 48];
    file[..4].copy_from_slice(b"wOF2");
    file[4..8].copy_from_slice(flavor);
    file[8..12].copy_from_slice(&(length as u32).to_be_bytes());
    file[12..14].copy_from_slice(&count.to_be_bytes());
    file[20..24].copy_from_slice(&(stream.len() as u32).to_be_bytes());
    [&file, directory, &stream].concat()
}

fn unpacked_tables(file: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    super::tables(&unpack(file, 1 << 16).expect("unpacks"))
}

#[test]
fn a_collection_gives_its_first_font() {
    // Two fonts share the last table.
    let directory = [
        &[NAME, 5, NAME, 6, POST, 4][..],
        &[0, 1, 0, 0, 2],
        &[2, 0, 1, 0, 0, 0, 2],
        &[2, 0, 1, 0, 0, 1, 2],
    ]
    .concat();
    let file = file(b"ttcf", 3, &directory, b"firstsecondpost");
    assert_eq!(
        unpacked_tables(&file),
        [(*b"name", b"first".to_vec()), (*b"post", b"post".to_vec())]
    );
}

#[test]
fn tags_can_be_part_of_the_directory() {
    let file = file(b"\0\x01\0\0", 1, b"\x3fabcd\x03", b"xyz");
    assert_eq!(unpacked_tables(&file), [(*b"abcd", b"xyz".to_vec())]);
}

#[test]
fn broken_directories_are_damaged() {
    let ttf = b"\0\x01\0\0";
    for (reason, file) in [
        ("no tables", file(ttf, 0, &[], b"x")),
        ("a table twice", file(ttf, 2, &[NAME, 1, NAME, 1], b"xy")),
        (
            "glyphs without offsets",
            file(ttf, 1, &[GLYF | PLAIN, 1], b"x"),
        ),
        (
            "offsets in another form than the glyphs",
            file(ttf, 2, &[GLYF | PLAIN, 1, LOCA, 1, 0], b"x"),
        ),
        (
            "data for offsets that are built",
            file(ttf, 2, &[GLYF, 1, 1, LOCA, 1, 1], b"xy"),
        ),
        (
            "an unknown form",
            file(ttf, 1, &[NAME | 1 << 6, 1, 1], b"x"),
        ),
        (
            "metrics without a font",
            file(ttf, 1, &[HMTX | 1 << 6, 1, 1], b"x"),
        ),
        (
            "a size with a leading zero",
            file(ttf, 1, &[NAME, 0x80, 1], b"x"),
        ),
        ("less data than the tables", file(ttf, 1, &[NAME, 2], b"x")),
        ("more data than the tables", file(ttf, 1, &[NAME, 1], b"xy")),
        (
            "a collection without fonts",
            file(b"ttcf", 1, &[NAME, 1, 0, 1, 0, 0, 0], b"x"),
        ),
        (
            "a collection with a table that is not there",
            file(
                b"ttcf",
                1,
                &[NAME, 1, 0, 1, 0, 0, 1, 1, 0, 1, 0, 0, 1],
                b"x",
            ),
        ),
    ] {
        assert_eq!(
            unpack(&file, 1 << 16),
            Err(UnpackError::Damaged),
            "{reason}"
        );
    }
}

/// `glyf` with one glyph per entry of `glyphs`: a triangle or an empty glyph.
fn packed_glyphs(glyphs: &[bool]) -> Vec<u8> {
    let triangles = glyphs.iter().filter(|&&filled| filled).count();
    let streams = [
        glyphs
            .iter()
            .flat_map(|&filled| [0, u8::from(filled)])
            .collect::<Vec<_>>(),
        vec![3; triangles],
        // Points on the curve, one to the right, one up, one to the left.
        [11, 1, 10].repeat(triangles),
        // The distances, then no instructions.
        [100, 100, 100, 0].repeat(triangles),
        Vec::new(),
        vec![0; glyphs.len().div_ceil(32) * 4],
        Vec::new(),
    ];
    let mut table = vec![0; 8];
    table[4..6].copy_from_slice(&(glyphs.len() as u16).to_be_bytes());
    for stream in &streams {
        table.extend((stream.len() as u32).to_be_bytes());
    }
    [table, streams.concat()].concat()
}

/// A file whose directory says that `glyf` and `loca` have `size` bytes.
fn glyphs_file(size: u8, glyphs: &[bool]) -> Vec<u8> {
    let table = packed_glyphs(glyphs);
    let (high, low) = ((table.len() >> 7) as u8, (table.len() & 0x7f) as u8);
    let mut directory = vec![GLYF, size];
    if high > 0 {
        directory.push(0x80 | high);
    }
    directory.extend([low, LOCA, size, 0]);
    file(b"\0\x01\0\0", 2, &directory, &table)
}

#[test]
fn glyphs_start_at_even_positions_whatever_size_the_file_says() {
    for size in [1, 44, 64] {
        let file = glyphs_file(size, &[true, false, true]);
        // Ten bytes, the end of the contour, no instructions, three flags
        // and three distances, and one byte that fills the last pair.
        let tables = unpacked_tables(&file);
        assert_eq!(tables[0].0, *b"glyf");
        assert_eq!(tables[0].1.len(), 40, "{size}");
        assert_eq!(tables[1], (*b"loca", vec![0, 0, 0, 10, 0, 10, 0, 20]));
    }
}

#[test]
fn rebuilt_glyphs_beyond_the_limit_are_too_large() {
    // The file says one byte, but each of its glyphs has twenty.
    let file = glyphs_file(1, &[true; 1000]);
    assert_eq!(unpack(&file, 1 << 14), Err(UnpackError::TooLarge(16_400)));
}
