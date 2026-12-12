#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;
use crate::deflate::encode_zlib;
use crate::geometry::Size;
use crate::pdf::configure::{ConfigurationBuilder, PdfVersion};
use crate::pdf::syntax::Pdf;
use crate::pdf::{Document, Error, SerializeSettings};

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 * (crc & 1));
        }
    }
    !crc
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = name.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// A 3x2 PNG with the given colour type and depth, a palette for indexed images.
fn png(color: u8, depth: u8, samples_per_pixel: usize, interlace: u8) -> Vec<u8> {
    let bytes_per_sample = usize::from(depth / 8).max(1);
    let mut raw = Vec::new();
    for y in 0..2usize {
        raw.push(0);
        for x in 0..3usize {
            for s in 0..samples_per_pixel * bytes_per_sample {
                raw.push((x * 40 + y * 10 + s * 3) as u8);
            }
        }
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend_from_slice(&3u32.to_be_bytes());
    header.extend_from_slice(&2u32.to_be_bytes());
    header.extend_from_slice(&[depth, color, 0, 0, interlace]);
    chunk(&mut out, b"IHDR", &header);
    if color == 3 {
        chunk(
            &mut out,
            b"PLTE",
            &[0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255],
        );
    }
    chunk(&mut out, b"IDAT", &encode_zlib(&raw));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn written(image: Image, settings: SerializeSettings) -> Result<Vec<u8>, Error> {
    let mut document = Document::new_with(settings);
    let mut page = document.start_page();
    page.surface().draw_image(image, Size::new(30.0, 20.0));
    page.finish();
    document.finish()
}

fn settings() -> SerializeSettings {
    SerializeSettings {
        compress_content_streams: false,
        xmp_metadata: false,
        ..SerializeSettings::default()
    }
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

#[test]
fn a_plain_png_keeps_its_zlib_stream_with_predictors() {
    let image = Image::from_png(png(2, 8, 3, 0).into(), false).unwrap();
    assert_eq!(image.size(), (3, 2));
    assert_eq!(
        image.embedding().map(|(kind, _)| kind),
        Some(ImageEmbedding::Png)
    );
    let bytes = written(image, settings()).unwrap();
    assert!(contains(
        &bytes,
        "/DecodeParms<</Predictor 15/Colors 3/BitsPerComponent 8/Columns 3>>"
    ));
    assert!(contains(&bytes, "/ColorSpace/DeviceRGB"));
    assert!(Pdf::new(bytes).is_ok());
}

#[test]
fn indexed_pngs_get_an_indexed_color_space() {
    let image = Image::from_png(png(3, 8, 1, 0).into(), false).unwrap();
    let bytes = written(image, settings()).unwrap();
    assert!(contains(&bytes, "/Indexed/DeviceRGB 3"));
}

#[test]
fn alpha_and_interlacing_force_decoding() {
    let rgba = Image::from_png(png(6, 8, 4, 0).into(), false).unwrap();
    assert_eq!(
        rgba.embedding().map(|(kind, _)| kind),
        Some(ImageEmbedding::Flate)
    );
    let bytes = written(rgba, settings()).unwrap();
    assert!(contains(&bytes, "/SMask "));

    let data = png(2, 8, 3, 1);
    assert!(Image::from_png_native(data.clone().into(), false).is_err());
}

#[test]
fn broken_images_are_reported_when_the_document_is_written() {
    assert!(Image::from_png(b"not a png".to_vec().into(), false).is_err());
    assert!(Image::from_jpeg(b"not a jpeg".to_vec().into(), false).is_err());
    assert!(Image::from_gif(b"not a gif".to_vec().into(), false).is_err());
    assert!(Image::from_webp(b"not a webp".to_vec().into(), false).is_err());

    // The header is fine, the pixel data is not a zlib stream.
    let mut data = png(2, 8, 3, 1);
    let at = data.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
    let end = data.windows(4).position(|w| w == b"IEND").unwrap() - 4;
    data.drain(at..end);
    let mut idat = Vec::new();
    chunk(&mut idat, b"IDAT", &[0x78, 0x9c, 0x01]);
    data.splice(at..at, idat);
    let image = Image::from_png(data.into(), false).unwrap();
    assert!(image.embedding().is_none());
    assert!(matches!(written(image, settings()), Err(Error::Image(..))));
}

#[test]
fn sixteen_bit_images_need_a_newer_version() {
    let data = png(2, 16, 3, 0);
    let image = Image::from_png(data.into(), false).unwrap();
    let old = ConfigurationBuilder::new()
        .with_version(PdfVersion::Pdf14)
        .finish()
        .unwrap();
    let error = written(
        image.clone(),
        SerializeSettings {
            configuration: old,
            ..settings()
        },
    );
    assert!(
        matches!(error, Err(Error::SixteenBitImage(..))),
        "{error:?}"
    );
    assert!(written(image, settings()).is_ok());
}

#[test]
fn custom_images_are_checked_for_size() {
    #[derive(Hash, Clone)]
    struct Pixels(Vec<u8>);
    impl CustomImage for Pixels {
        fn color_channel(&self) -> &[u8] {
            &self.0
        }
        fn alpha_channel(&self) -> Option<&[u8]> {
            None
        }
        fn bits_per_component(&self) -> BitsPerComponent {
            BitsPerComponent::Eight
        }
        fn size(&self) -> (u32, u32) {
            (2, 2)
        }
        fn icc_profile(&self) -> Option<&[u8]> {
            None
        }
        fn color_space(&self) -> ImageColorspace {
            ImageColorspace::Rgb
        }
    }
    assert!(Image::from_custom(Pixels(vec![0; 12]), false).is_ok());
    assert!(Image::from_custom(Pixels(vec![0; 11]), false).is_err());
}

#[test]
fn rgba_pixels_without_transparency_have_no_mask() {
    let opaque = Image::from_rgba8([1, 2, 3, 255].repeat(4), 2, 2);
    let bytes = written(opaque, settings()).unwrap();
    assert!(!contains(&bytes, "/SMask "));
}
