//! The header readers against imagesize 0.15, which the engine used before
//! (a dev-dependency kept for this comparison): every raster image in the
//! repository, every prefix of the fixtures, generated headers of every
//! variant and mutated headers. Where the readers are deliberately stricter
//! or more exact, a test says so.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

use std::path::{Path, PathBuf};

use proptest::prelude::*;

use super::{Format, HeaderError, ImageSize, has_bounded_png_metadata, webp_frame_size};

fn size(bytes: &[u8]) -> Result<ImageSize, HeaderError> {
    Format::sniff(bytes)
        .ok_or(HeaderError::Corrupt("unknown format"))?
        .size(bytes)
}

fn reference(bytes: &[u8]) -> Option<ImageSize> {
    let size = imagesize::blob_size(bytes).ok()?;
    Some(ImageSize {
        width: u32::try_from(size.width).ok()?,
        height: u32::try_from(size.height).ok()?,
    })
}

/// imagesize reads a lossy WebP's width and height with their scale bits.
fn without_scale_bits(bytes: &[u8], size: ImageSize) -> ImageSize {
    if bytes.get(12..16) == Some(b"VP8 ".as_slice()) {
        ImageSize {
            width: size.width & 0x3FFF,
            height: size.height & 0x3FFF,
        }
    } else {
        size
    }
}

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Raster images below `dir`, recognized by their signature.
fn images(dir: &Path, found: &mut Vec<(PathBuf, Vec<u8>)>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
    {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            images(&path, found);
        } else {
            let bytes = std::fs::read(&path).expect("file");
            if Format::sniff(&bytes).is_some() {
                found.push((path, bytes));
            }
        }
    }
}

fn fixtures() -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    images(&repository().join("fixtures"), &mut found);
    found
}

#[test]
fn png_batching_excludes_metadata_with_independent_resource_costs() {
    let rgba = std::fs::read(repository().join("fixtures/images/rgba.png")).expect("fixture");
    assert!(has_bounded_png_metadata(&rgba));
    for chunk in [b"iCCP", b"iTXt", b"zTXt", b"eXIf"] {
        // Check before and after the pixel data, independently of whether
        // the decoder would accept the chunk's contents.
        for offset in [33, rgba.len() - 12] {
            let mut image = rgba.clone();
            let mut metadata = [0; 12];
            metadata[4..8].copy_from_slice(chunk);
            drop(image.splice(offset..offset, metadata));
            assert!(!has_bounded_png_metadata(&image));
        }
    }
}

#[test]
fn every_raster_image_of_the_repository_matches() {
    let mut found = fixtures();
    // Include the larger PNGs used for releases and visual regression tests.
    images(&repository().join(".github/assets"), &mut found);
    images(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/visual"),
        &mut found,
    );
    let formats: Vec<Format> = found
        .iter()
        .filter_map(|(_, bytes)| Format::sniff(bytes))
        .collect();
    for format in [Format::Png, Format::Jpeg, Format::Gif, Format::Webp] {
        assert!(formats.contains(&format), "no {} image", format.name());
    }
    for (path, bytes) in &found {
        let ours = size(bytes).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_eq!(Some(ours), reference(bytes), "{}", path.display());
    }
}

/// Neither reader accepts a cut header, and imagesize never needs more of
/// the file than these readers do; once both have enough, they agree.
#[test]
fn prefixes_of_the_fixtures() {
    for (path, bytes) in fixtures() {
        let full = size(&bytes).expect("fixture");
        let needed = (0..=bytes.len())
            .find(|&len| size(&bytes[..len]).is_ok())
            .expect("the whole file");
        for len in 0..needed {
            assert!(size(&bytes[..len]).is_err(), "{}: {len}", path.display());
        }
        for len in needed..=bytes.len().min(needed + 64) {
            assert_eq!(size(&bytes[..len]), Ok(full), "{}: {len}", path.display());
            assert_eq!(reference(&bytes[..len]), Some(full), "{}", path.display());
        }
    }
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

fn gif(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend(width.to_le_bytes());
    bytes.extend(height.to_le_bytes());
    bytes.extend([0, 0, 0]);
    bytes
}

#[test]
fn gif_first_frame_follows_color_tables_and_extensions() {
    let mut image = gif(1, 1);
    // Two entries in the global color table.
    image[10] = 0x80;
    image.extend([0; 6]);
    // Graphic control and a comment with two sub-blocks.
    image.extend_from_slice(b"\x21\xF9\x04\0\0\0\0\0");
    image.extend_from_slice(b"\x21\xFE\x02ok\x01!\0");
    // A 4 × 3 first frame with its own color table.
    image.extend_from_slice(b"\x2C\0\0\0\0\x04\0\x03\0\x80");
    image.extend([0; 6]);
    // LZW code size and first data sub-block size suffice for metadata.
    image.extend([2, 1]);
    assert_eq!(
        super::gif_first_frame_size(&image),
        Ok(ImageSize {
            width: 4,
            height: 3
        })
    );
    for len in 0..image.len() {
        assert_eq!(
            super::gif_first_frame_size(&image[..len]),
            Err(HeaderError::Truncated),
            "prefix of {len} bytes"
        );
    }

    let mut frameless = gif(1, 1);
    frameless.push(0x3B);
    assert_eq!(
        super::gif_first_frame_size(&frameless),
        Err(HeaderError::Corrupt("no image frame"))
    );
}

fn webp(chunk: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
    bytes.extend(chunk);
    bytes.extend(u32::try_from(payload.len()).expect("small").to_le_bytes());
    bytes.extend(payload);
    bytes
}

fn vp8(width: u16, height: u16) -> Vec<u8> {
    let mut payload = vec![0x50, 0x02, 0x00, 0x9D, 0x01, 0x2A];
    payload.extend(width.to_le_bytes());
    payload.extend(height.to_le_bytes());
    webp(b"VP8 ", &payload)
}

fn vp8l(width: u32, height: u32) -> Vec<u8> {
    let bits = (width - 1) | ((height - 1) << 14);
    let mut payload = vec![0x2F];
    payload.extend(bits.to_le_bytes());
    webp(b"VP8L", &payload)
}

fn vp8x(width: u32, height: u32) -> Vec<u8> {
    let mut payload = vec![0x10, 0, 0, 0];
    payload.extend(&(width - 1).to_le_bytes()[..3]);
    payload.extend(&(height - 1).to_le_bytes()[..3]);
    webp(b"VP8X", &payload)
}

#[test]
fn extended_webp_checks_the_first_animation_frame_header_and_payload() {
    let mut extended = vp8x(1, 1);
    let mut frame = vec![0; 16];
    frame[6] = 1; // The frame declares 2 × 1 pixels.
    extended.extend_from_slice(&webp(b"ANMF", &frame)[12..]);
    assert_eq!(
        webp_frame_size(&extended),
        Some(ImageSize {
            width: 2,
            height: 1
        }),
    );

    extended.truncate(30);
    frame.extend_from_slice(&vp8(4, 3)[12..]);
    extended.extend_from_slice(&webp(b"ANMF", &frame)[12..]);
    let mut later_frame = vec![0; 16];
    later_frame.extend_from_slice(&vp8(8, 8)[12..]);
    extended.extend_from_slice(&webp(b"ANMF", &later_frame)[12..]);
    assert_eq!(
        webp_frame_size(&extended),
        Some(ImageSize {
            width: 4,
            height: 3
        }),
    );
}

/// A JPEG with `segments` (marker, payload) before a frame header of type
/// `sof` with `components` components.
fn jpeg(segments: &[(u8, Vec<u8>)], sof: u8, width: u16, height: u16, components: u8) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8];
    for (marker, payload) in segments {
        bytes.extend([0xFF, *marker]);
        bytes.extend(
            u16::try_from(payload.len() + 2)
                .expect("short")
                .to_be_bytes(),
        );
        bytes.extend(payload);
    }
    bytes.extend([0xFF, sof]);
    bytes.extend((8 + 3 * u16::from(components)).to_be_bytes());
    bytes.push(8);
    bytes.extend(height.to_be_bytes());
    bytes.extend(width.to_be_bytes());
    bytes.push(components);
    for id in 1..=components {
        bytes.extend([id, 0x11, 0]);
    }
    bytes
}

const FRAME_MARKERS: [u8; 13] = [
    0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF,
];

fn agree(bytes: &[u8], width: u32, height: u32) {
    let expected = ImageSize { width, height };
    assert_eq!(size(bytes), Ok(expected));
    assert_eq!(reference(bytes), Some(expected));
}

proptest! {
    #[test]
    fn generated_headers(width in 1u16.., height in 1u16..) {
        let (w, h) = (u32::from(width), u32::from(height));
        agree(&png((w << 8) | 7, (h << 4) | 3), (w << 8) | 7, (h << 4) | 3);
        agree(&gif(width, height), w, h);
        agree(&vp8(width & 0x3FFF, height & 0x3FFF), w & 0x3FFF, h & 0x3FFF);
        agree(&vp8l(w.min(0x4000), h.min(0x4000)), w.min(0x4000), h.min(0x4000));
        agree(&vp8x((w << 8) | 9, (h << 8) | 1), (w << 8) | 9, (h << 8) | 1);
    }

    #[test]
    fn generated_jpeg_headers(
        segments in prop::collection::vec(
            (prop::sample::select(vec![0xDB, 0xC4, 0xDD, 0xFE, 0xE0, 0xE1, 0xED, 0xEE, 0xC8, 0xCC]),
             prop::collection::vec(any::<u8>(), 0..300)),
            0..6,
        ),
        sof in prop::sample::select(FRAME_MARKERS.to_vec()),
        width in any::<u16>(),
        height in any::<u16>(),
        components in 1u8..=4,
    ) {
        let bytes = jpeg(&segments, sof, width, height, components);
        agree(&bytes, u32::from(width), u32::from(height));
    }

    /// Damaged headers: no reader panics, and where both read a size, it
    /// is the same.
    #[test]
    fn mutated_headers(
        file in 0usize..5,
        flips in prop::collection::vec((0usize..64, any::<u8>()), 1..4),
        cut in 0usize..400,
    ) {
        let mut found = fixtures();
        found.sort();
        let mut bytes = found[file % found.len()].1.clone();
        for (offset, value) in flips {
            if let Some(byte) = bytes.get_mut(offset) {
                *byte = value;
            }
        }
        bytes.truncate(cut.max(12));
        if let (Ok(ours), Some(theirs)) = (size(&bytes), reference(&bytes)) {
            prop_assert_eq!(ours, without_scale_bits(&bytes, theirs));
        }
    }

    #[test]
    fn arbitrary_bytes_after_a_signature(
        signature in prop::sample::select(vec![
            b"\x89PNG\r\n\x1a\n".to_vec(),
            vec![0xFF, 0xD8, 0xFF],
            b"GIF89a".to_vec(),
            b"RIFF\0\0\0\0WEBPVP8 ".to_vec(),
            b"RIFF\0\0\0\0WEBPVP8L".to_vec(),
            b"RIFF\0\0\0\0WEBPVP8X".to_vec(),
        ]),
        rest in prop::collection::vec(any::<u8>(), 0..200),
    ) {
        let mut bytes = signature;
        bytes.extend(rest);
        if let (Ok(ours), Some(theirs)) = (size(&bytes), reference(&bytes)) {
            prop_assert_eq!(ours, without_scale_bits(&bytes, theirs));
        }
    }
}

/// The deliberate differences: these readers follow the format where
/// imagesize reads fixed offsets.
#[test]
fn stricter_and_more_exact_than_imagesize() {
    // A lossy WebP's scale bits are not part of its size.
    let scaled = vp8(0x4000 | 640, 0x8000 | 480);
    assert_eq!(
        size(&scaled),
        Ok(ImageSize {
            width: 640,
            height: 480
        })
    );
    assert_eq!(
        reference(&scaled),
        Some(ImageSize {
            width: 0x4000 | 640,
            height: 0x8000 | 480
        })
    );

    // Fill bytes before a marker (T.81, B.1.1.2).
    let mut filled = jpeg(&[], 0xC0, 300, 200, 3);
    filled.splice(2..2, [0xFF, 0xFF]);
    assert_eq!(
        size(&filled),
        Ok(ImageSize {
            width: 300,
            height: 200
        })
    );
    assert_eq!(reference(&filled), None);

    // A PNG whose first chunk is not IHDR, an incomplete IHDR, a GIF
    // without its whole screen descriptor, a VP8 frame without its start
    // code, a VP8L chunk without its signature, a JPEG frame header cut
    // short and a second start-of-image marker.
    let mut not_ihdr = png(10, 10);
    not_ihdr[12..16].copy_from_slice(b"IDAT");
    let mut short_gif = gif(10, 10);
    short_gif.truncate(12);
    let mut no_start_code = vp8(10, 10);
    no_start_code[24] = 0;
    let mut no_signature = vp8l(10, 10);
    no_signature[20] = 0;
    let mut cut_frame = jpeg(&[], 0xC0, 10, 10, 3);
    cut_frame.truncate(cut_frame.len() - 2);
    let mut nested = jpeg(&[], 0xC0, 10, 10, 1);
    nested.splice(
        2..2,
        [0xFF, 0xD8, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xD9, 0x00, 0x02],
    );
    for bytes in [
        &png(10, 10)[..28],
        &not_ihdr,
        &short_gif,
        &no_start_code,
        &no_signature,
        &cut_frame,
        &nested,
    ] {
        assert!(size(bytes).is_err(), "{bytes:02x?}");
        assert!(reference(bytes).is_some(), "{bytes:02x?}");
    }
}

#[test]
fn segment_lengths_are_checked() {
    for bytes in [
        // A length below 2 and a frame header shorter than one component.
        vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x01],
        vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x08, 8, 0, 1, 0, 1, 0],
        // Image data or the end before a frame header.
        vec![0xFF, 0xD8, 0xFF, 0xDA, 0x00, 0x02],
        vec![0xFF, 0xD8, 0xFF, 0xD9],
        // A segment past the end, and fill bytes up to the end.
        vec![0xFF, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF, 0, 0],
        vec![0xFF, 0xD8, 0xFF, 0xFF, 0xFF],
    ] {
        assert!(size(&bytes).is_err(), "{bytes:02x?}");
    }
    // Restart markers and TEM have no length.
    let mut standalone = jpeg(&[], 0xC2, 7, 5, 1);
    standalone.splice(2..2, [0xFF, 0xD0, 0xFF, 0x01]);
    assert_eq!(
        size(&standalone),
        Ok(ImageSize {
            width: 7,
            height: 5
        })
    );
}
