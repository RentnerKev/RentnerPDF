use super::*;

fn image(alpha: Option<Vec<u8>>, color_space: ImageColorSpace) -> FilterResult<'static> {
    FilterResult {
        data: Cow::Borrowed(&[1, 2, 3, 4, 5, 6]),
        image_data: Some(ImageData {
            alpha,
            color_space: Some(color_space),
            bits_per_component: 8,
            width: 3,
            height: 2,
        }),
    }
}

#[test]
fn a_packed_image_arrives_unchanged() {
    for (alpha, color_space) in [
        (None, ImageColorSpace::Gray),
        (Some(vec![7; 6]), ImageColorSpace::Rgb),
        (None, ImageColorSpace::Cmyk),
        (Some(vec![9; 6]), ImageColorSpace::Unknown(255)),
    ] {
        let packed = pack_image(image(alpha.clone(), color_space)).unwrap();
        let unpacked = unpack_image(packed).unwrap();
        assert_eq!(unpacked.data.as_ref(), [1, 2, 3, 4, 5, 6]);
        let info = unpacked.image_data.unwrap();
        assert_eq!(info.alpha, alpha);
        assert_eq!(
            format!("{:?}", info.color_space),
            format!("{:?}", Some(color_space))
        );
        assert_eq!(
            (info.width, info.height, info.bits_per_component),
            (3, 2, 8)
        );
    }
}

#[test]
fn other_bytes_are_no_image() {
    let packed = pack_image(image(Some(vec![7; 6]), ImageColorSpace::Rgb)).unwrap();
    for length in 0..packed.len() {
        assert!(unpack_image(packed[packed.len() - length..].to_vec()).is_none());
    }
    // A colour space, a depth and lengths that no image has.
    for (field, value) in [(2, 300_u32), (3, 256), (4, 100), (4, 5), (5, 5)] {
        let mut bytes = packed.clone();
        let start = bytes.len() - (FIELDS - field) * 4;
        bytes[start..start + 4].copy_from_slice(&value.to_le_bytes());
        assert!(unpack_image(bytes).is_none(), "field {field}: {value}");
    }
}
