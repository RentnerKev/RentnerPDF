#![allow(clippy::expect_used, reason = "test code asserts invariants")]

use super::{encode_zlib, png, png_file, upright};
use crate::pdf::image::Image;

#[test]
fn decoded_samples_become_a_png_with_the_same_pixels() {
    let rows = [0, 10, 20, 30, 128, 40, 50, 60, 255];
    let source = png_file((2, 1), 8, png::Color::Rgba, None, &encode_zlib(&rows));
    let image = Image::from_png(source.into()).expect("valid PNG");
    let file = image.web_file().expect("a web file");
    let png = png::Png::read(&file).expect("valid PNG");
    assert_eq!(png.header.size, (2, 1));
    assert_eq!(png.decode().expect("pixels"), &rows[1..]);
}

#[test]
fn an_embedded_png_keeps_its_rows_and_palette() {
    let rows = encode_zlib(&[0, 0, 1]);
    let palette = [255, 0, 0, 0, 0, 255];
    let source = png_file((2, 1), 8, png::Color::Indexed, Some(&palette), &rows);
    let image = Image::from_png(source.clone().into()).expect("valid PNG");
    assert_eq!(image.web_file().as_deref(), Some(source.as_slice()));
}

#[test]
fn a_jpeg_loses_only_its_exif_segments() {
    let jfif = [0xFF, 0xE0, 0, 4, 1, 2];
    let exif = [0xFF, 0xE1, 0, 8, b'E', b'x', b'i', b'f', 0, 0];
    let scan = [0xFF, 0xDA, 0, 2, 0xFF, 0xE1, 9];
    let rotated = [&[0xFF, 0xD8][..], &jfif, &exif, &scan].concat();
    let plain = [&[0xFF, 0xD8][..], &jfif, &scan].concat();
    assert_eq!(upright(&rotated).as_ref(), plain);
    assert!(matches!(upright(&plain), std::borrow::Cow::Borrowed(_)));
    assert_eq!(upright(&[0xFF, 0xD8]).as_ref(), [0xFF, 0xD8]);
    assert_eq!(upright(&[]).as_ref(), [0_u8; 0]);
}
