use super::{MAX_PIXELS, decode, decode_with_limit};
use crate::interpreter::syntax::object::FromBytes;
use crate::interpreter::syntax::object::dict::Dict;
use crate::interpreter::syntax::object::stream::{FilterResult, ImageDecodeParams};

const INDEXED: ImageDecodeParams = ImageDecodeParams {
    is_indexed: true,
    bpc: None,
    num_components: None,
    target_dimension: None,
    width: 0,
    height: 0,
};

// Decodes with both pixel formats and returns both results.
fn decode_both(data: &[u8], params: &[u8], max_pixels: u64) -> [Option<FilterResult<'static>>; 2] {
    let params = Dict::from_bytes(params).unwrap();

    [ImageDecodeParams::default(), INDEXED]
        .map(|image_params| decode_with_limit(data, &params, &image_params, max_pixels))
}

fn height(result: &FilterResult<'_>) -> u32 {
    result.image_data.as_ref().unwrap().height
}

#[test]
fn issue1258() {
    let params = Dict::from_bytes(b"<< /K 0 /Columns 8 /Rows 1 >>").unwrap();

    let decoded = decode(&[0x35, 0x14], &params, &ImageDecodeParams::default()).unwrap();

    assert_eq!(decoded.data.as_ref(), &[0; 8]);
    assert_eq!(decoded.image_data.unwrap().height, 1);
}

#[test]
fn unknown_rows() {
    let params = Dict::from_bytes(b"<< /K 0 /Columns 8 >>").unwrap();

    let decoded = decode(&[0x35, 0x14], &params, &ImageDecodeParams::default()).unwrap();
    assert_eq!(decoded.data.as_ref(), &[0; 8]);
    assert_eq!(decoded.image_data.unwrap().height, 1);

    let decoded = decode(&[0x35, 0x14], &params, &INDEXED).unwrap();
    assert_eq!(decoded.data.as_ref(), &[0]);
    assert_eq!(decoded.image_data.unwrap().height, 1);
}

#[test]
fn rejects_zero_and_oversized_columns() {
    for params in [
        &b"<< /K -1 /Columns 0 >>"[..],
        b"<< /K -1 /Columns 1073741825 >>",
        b"<< /K -1 /Columns 4294967295 >>",
    ] {
        assert!(
            decode_both(&[0xFF], params, MAX_PIXELS)
                .iter()
                .all(Option::is_none)
        );
    }
}

#[test]
fn rejects_an_oversized_known_height_before_allocating() {
    // 65536 × 65536 pixels would be 4 GiB at 8 bits per pixel.
    let params = b"<< /K -1 /Columns 65536 /Rows 65536 >>";

    assert!(
        decode_both(&[0xFF], params, MAX_PIXELS)
            .iter()
            .all(Option::is_none)
    );

    let params = Dict::from_bytes(b"<< /K -1 /Columns 65536 >>").unwrap();
    let image_params = ImageDecodeParams {
        height: 65536,
        ..Default::default()
    };
    assert!(decode(&[0xFF], &params, &image_params).is_none());
}

#[test]
fn stops_unknown_rows_at_the_limit() {
    // Every bit is a vertical mode V0 against the all-white reference row: a full row.
    // 1 KiB of data would be 8192 rows of 1728 pixels; the limit allows 100.
    let data = [0xFF; 1024];

    for result in decode_both(&data, b"<< /K -1 >>", 1728 * 100) {
        assert!(result.is_none());
    }

    for result in decode_both(&data[..12], b"<< /K -1 >>", 1728 * 100) {
        assert_eq!(height(&result.unwrap()), 96);
    }
}

#[test]
fn takes_rows_up_to_the_limit_when_the_data_ends_there() {
    // Two rows, the second all black: horizontal mode (001) with white 0 (00110101) and
    // black 8 (000101), then EOFB.
    let data = [
        0b1001_0011,
        0b0101_0001,
        0b0100_0000,
        0b0000_0100,
        0b0000_0000,
        0b0100_0000,
    ];

    let [luma, packed] = decode_both(&data, b"<< /K -1 /Columns 8 >>", 16);
    let (luma, packed) = (luma.unwrap(), packed.unwrap());
    assert_eq!(luma.data.as_ref(), [[0xFF; 8], [0; 8]].concat());
    assert_eq!(packed.data.as_ref(), [0xFF, 0]);
    assert_eq!((height(&luma), height(&packed)), (2, 2));

    assert!(
        decode_both(&data, b"<< /K -1 /Columns 8 >>", 15)
            .iter()
            .all(Option::is_none)
    );
}

#[test]
fn pads_missing_rows_of_a_known_height_in_both_formats() {
    // One all-black row: horizontal mode (001) with white 0 (00110101) and black 12
    // (0000111). The data ends there, so the other 3 rows are white.
    let data = [0b0010_0110, 0b1010_0001, 0b1100_0000];

    let [luma, packed] = decode_both(&data, b"<< /K -1 /Columns 12 /Rows 4 >>", MAX_PIXELS);
    let (luma, packed) = (luma.unwrap(), packed.unwrap());
    assert_eq!(
        luma.data.as_ref(),
        [[0; 12], [0xFF; 12], [0xFF; 12], [0xFF; 12]].concat()
    );
    assert_eq!(
        packed.data.as_ref(),
        [0, 0, 0xFF, 0xF0, 0xFF, 0xF0, 0xFF, 0xF0]
    );
    assert_eq!((height(&luma), height(&packed)), (4, 4));
}

#[test]
fn fails_without_decoded_rows() {
    for params in [
        &b"<< /K -1 /Columns 8 /Rows 4 >>"[..],
        b"<< /K -1 /Columns 8 >>",
    ] {
        // Empty data, and data that starts with an EOFB.
        let inputs: [&[u8]; 2] = [&[], &[0x00, 0x10, 0x01]];

        for data in inputs {
            assert!(
                decode_both(data, params, MAX_PIXELS)
                    .iter()
                    .all(Option::is_none)
            );
        }
    }
}
