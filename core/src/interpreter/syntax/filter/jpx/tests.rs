use super::{decode, scale};
use crate::interpreter::codec::jpx::test_codestream::{Builder, jp2_gray_with_alpha};
use crate::interpreter::syntax::object::stream::{ImageColorSpace, ImageDecodeParams};

fn params(num_components: Option<u8>, is_indexed: bool) -> ImageDecodeParams {
    ImageDecodeParams {
        is_indexed,
        bpc: Some(8),
        num_components,
        ..ImageDecodeParams::default()
    }
}

#[test]
fn indexed_images_keep_the_precision_of_the_codestream() {
    let codestream = Builder::new(5, 3).precision(4).build();
    let result = decode(&codestream, &params(Some(1), true)).expect("decodes");
    let image = result.image_data.expect("image data");

    // The dictionary's 8 bits do not apply: 4-bit indices, two per byte, rows padded.
    assert_eq!(image.bits_per_component, 4);
    assert_eq!(result.data.len(), 3 * 3);
}

#[test]
fn alpha_stays_eight_bits_when_the_colour_is_rescaled() {
    let data = jp2_gray_with_alpha(&Builder::new(4, 2).precision(4).components(2).build(), 4);
    let result = decode(&data, &params(None, true)).expect("decodes");
    let image = result.image_data.expect("image data");

    assert_eq!(image.bits_per_component, 4);
    assert!(matches!(image.color_space, Some(ImageColorSpace::Gray)));
    assert_eq!(result.data.len(), 2 * 2);
    assert_eq!(image.alpha.expect("alpha").len(), 4 * 2);
}

#[test]
fn raw_codestreams_take_the_channels_of_the_dictionary() {
    let codestream = Builder::new(3, 2).components(4).build();

    let cmyk = decode(&codestream, &params(Some(4), false)).expect("decodes");
    let cmyk = cmyk.image_data.expect("image data");
    assert!(matches!(cmyk.color_space, Some(ImageColorSpace::Cmyk)));
    assert!(cmyk.alpha.is_none());

    let rgba = decode(&codestream, &params(Some(3), false)).expect("decodes");
    let rgba = rgba.image_data.expect("image data");
    assert!(matches!(rgba.color_space, Some(ImageColorSpace::Rgb)));
    assert_eq!(rgba.alpha.expect("alpha").len(), 3 * 2);

    // Components that do not fit the dictionary fall back to the codestream's own view.
    let fallback = decode(&codestream, &params(Some(1), false)).expect("decodes");
    let fallback = fallback.image_data.expect("image data");
    assert!(matches!(fallback.color_space, Some(ImageColorSpace::Rgb)));
    assert!(fallback.alpha.is_some());
}

#[test]
fn many_channels_with_alpha_do_not_overflow() {
    let codestream = Builder::new(2, 1).components(256).build();
    let result = decode(&codestream, &params(Some(255), false)).expect("decodes");
    let image = result.image_data.expect("image data");

    assert!(matches!(
        image.color_space,
        Some(ImageColorSpace::Unknown(255))
    ));
    assert_eq!(result.data.len(), 255 * 2);
    assert_eq!(image.alpha.expect("alpha").len(), 2);
}

#[test]
fn scaling_rejects_unwritable_sizes_and_truncates_in_bytes() {
    assert_eq!(scale(&[255], 33, 1, 1, 1), None);
    assert_eq!(scale(&[], 4, 0, 1, 1), None);
    assert_eq!(
        scale(&[255; 4], 32, 1, 4, 1),
        Some(vec![0xFF; 16]),
        "32 bits are written in full"
    );
    // Two of three rows: the output ends after the written rows.
    assert_eq!(scale(&[0, 255, 255, 0], 4, 1, 2, 3), Some(vec![0x0F, 0xF0]));
}
