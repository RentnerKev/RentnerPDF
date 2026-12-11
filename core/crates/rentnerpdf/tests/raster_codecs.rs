//! Validate the samples and encoded streams produced by the raster codecs.
mod common;

use rentnerpdf::{ErrorCode, ImageEmbedding, RenderInput, RenderOutput};
use rentnerpdf_interpret::syntax::Pdf;
use rentnerpdf_interpret::syntax::object::{Name, Object, Stream};
use rentnerpdf_pdf::deflate::encode_zlib;

const RGB_PROFILE: &[u8] = include_bytes!("../../rentnerpdf-pdf/icc/sRGB-v4.icc");

fn render(asset: Vec<u8>) -> RenderOutput {
    let json = br#"{"v":1,"pages":[{"children":[{"t":"image","asset":0}]}]}"#;
    common::engine()
        .render_detailed(RenderInput::new(json).with_assets(vec![asset]))
        .expect("render image")
}

fn images(pdf: &Pdf) -> Vec<Stream<'_>> {
    pdf.objects()
        .into_iter()
        .filter_map(|object| match object {
            Object::Stream(stream)
                if stream
                    .dict()
                    .get::<Name<'_>>("Subtype")
                    .is_some_and(|name| name.as_ref() == b"Image") =>
            {
                Some(stream)
            }
            _ => None,
        })
        .collect()
}

fn assert_samples(result: RenderOutput, bit_depth: i32, color: &[u8], alpha: &[u8]) {
    assert_eq!(samples(result, bit_depth, alpha), color);
}

fn samples(result: RenderOutput, bit_depth: i32, alpha: &[u8]) -> Vec<u8> {
    let pdf = Pdf::new(result.pdf).expect("parse PDF");
    let images = images(&pdf);
    assert_eq!(images.len(), if alpha.is_empty() { 1 } else { 2 });
    let (image, mask_bytes) = if alpha.is_empty() {
        (&images[0], 0)
    } else {
        let image = images
            .iter()
            .find(|image| image.dict().contains_key("SMask"))
            .expect("image with soft mask");
        let mask: Stream<'_> = image.dict().get("SMask").expect("soft mask stream");
        assert_eq!(mask.dict().get::<i32>("BitsPerComponent"), Some(bit_depth));
        assert_eq!(
            mask.decoded_data().expect("decode soft mask").as_ref(),
            alpha
        );
        (image, mask.raw_data().len())
    };
    assert_eq!(image.dict().get::<i32>("BitsPerComponent"), Some(bit_depth));
    assert_eq!(result.image_diagnostics.len(), 1);
    let diagnostic = &result.image_diagnostics[0];
    assert_eq!(diagnostic.embedding, ImageEmbedding::Decoded);
    assert_eq!(
        diagnostic.embedded_bytes,
        image.raw_data().len() + mask_bytes
    );
    image
        .decoded_data()
        .expect("decode color")
        .as_ref()
        .to_vec()
}

fn png(info: png::Info<'_>, idat: &[u8]) -> Vec<u8> {
    let mut image = Vec::new();
    let mut writer = png::Encoder::with_info(&mut image, info)
        .expect("test PNG info")
        .write_header()
        .expect("test PNG header");
    // Split the zlib header itself across IDAT chunks.
    for data in [&idat[..1], &idat[1..]] {
        writer
            .write_chunk(png::chunk::IDAT, data)
            .expect("test IDAT");
    }
    writer.finish().expect("test IEND");
    image
}

#[test]
fn png_filters_restore_color_and_alpha_samples() {
    let mut info = png::Info::with_size(2, 5);
    info.color_type = png::ColorType::Rgba;
    // The following rows encode the same pixels using filters 0 through 4.
    let rows = [
        [0, 10, 20, 30, 40, 50, 60, 70, 80],
        [1, 10, 20, 30, 40, 40, 40, 40, 40],
        [2, 0, 0, 0, 0, 0, 0, 0, 0],
        [3, 5, 10, 15, 20, 20, 20, 20, 20],
        [4, 0, 0, 0, 0, 0, 0, 0, 0],
    ];
    let data = png(info, &encode_zlib(rows.as_flattened()));
    assert_samples(
        render(data),
        8,
        &[10, 20, 30, 50, 60, 70].repeat(5),
        &[40, 80].repeat(5),
    );
}

#[test]
fn png_adam7_unpacks_palette_indices_and_partial_transparency() {
    let palette = [[16, 32, 48], [64, 80, 96], [112, 128, 144], [160, 176, 192]];
    let mut info = png::Info::with_size(3, 3);
    info.interlaced = true;
    info.color_type = png::ColorType::Indexed;
    info.bit_depth = png::BitDepth::Two;
    info.palette = Some(palette.as_flattened().into());
    info.trns = Some(b"\0\x7f".as_slice().into());
    let rows = [
        [0, 0],
        [0, 0x80],
        [0, 0x30],
        [0, 0x40],
        [0, 0x80],
        [0, 0xe4],
    ];
    let colors: Vec<u8> = [0, 1, 2, 3, 2, 1, 0, 2, 3]
        .into_iter()
        .flat_map(|index| palette[index])
        .collect();
    assert_samples(
        render(png(info, &encode_zlib(rows.as_flattened()))),
        8,
        &colors,
        &[0, 127, 255, 255, 255, 127, 0, 255, 255],
    );
}

#[test]
fn png_preserves_16_bit_grayscale_and_alpha() {
    let mut info = png::Info::with_size(2, 1);
    info.color_type = png::ColorType::GrayscaleAlpha;
    info.bit_depth = png::BitDepth::Sixteen;
    let rows = [0, 1, 2, 3, 4, 5, 6, 7, 8];
    assert_samples(
        render(png(info, &encode_zlib(&rows))),
        16,
        &[1, 2, 5, 6],
        &[3, 4, 7, 8],
    );
}

#[test]
fn png_rejects_a_bad_chunk_crc_with_intact_zlib_data() {
    let mut info = png::Info::with_size(1, 1);
    info.color_type = png::ColorType::Rgba;
    let mut image = png(info, &encode_zlib(&[0, 1, 2, 3, 4]));
    let idat = image
        .windows(4)
        .position(|bytes| bytes == b"IDAT")
        .expect("IDAT");
    let len = u32::from_be_bytes(image[idat - 4..idat].try_into().unwrap()) as usize;
    image[idat + 4 + len] ^= 1;
    let error = common::render(
        r#"{"v":1,"pages":[{"children":[{"t":"image","asset":0}]}]}"#,
        vec![image],
    )
    .expect_err("invalid PNG chunk CRC");
    common::assert_error(&error, ErrorCode::UnsupportedImage, "pages[0].children[0]");
}

#[test]
fn png_rejects_bad_zlib_checksums_and_incomplete_rows() {
    let rows = [0, 1, 2, 3, 4];
    let mut bad_checksum = encode_zlib(&rows);
    *bad_checksum.last_mut().expect("checksum") ^= 1;
    for data in [bad_checksum, encode_zlib(&rows[..4])] {
        let mut info = png::Info::with_size(1, 1);
        info.color_type = png::ColorType::Rgba;
        let error = common::render(
            r#"{"v":1,"pages":[{"children":[{"t":"image","asset":0}]}]}"#,
            vec![png(info, &data)],
        )
        .expect_err("invalid PNG raster");
        common::assert_error(&error, ErrorCode::UnsupportedImage, "pages[0].children[0]");
    }
}

#[test]
fn png_passes_through_indexed_data_and_embeds_its_rgb_profile() {
    let mut info = png::Info::with_size(2, 1);
    info.color_type = png::ColorType::Indexed;
    info.bit_depth = png::BitDepth::One;
    info.palette = Some(b"\x00\x10\x20\x80\x90\xa0".as_slice().into());
    info.icc_profile = Some(RGB_PROFILE.into());
    let mut idat = encode_zlib(&[0, 0x40]);
    // Padding after the zlib stream is allowed in the last IDAT.
    idat.extend([0, 0, 0]);
    let result = render(png(info, &idat));
    let diagnostic = &result.image_diagnostics[0];
    assert_eq!(diagnostic.embedding, ImageEmbedding::PngPassThrough);
    assert_eq!(diagnostic.embedded_bytes, idat.len());
    assert!(common::contains(&result.pdf, "/Indexed"));
    assert!(common::contains(&result.pdf, "/ICCBased"));
    let pdf = Pdf::new(result.pdf).expect("parse PDF");
    assert_eq!(images(&pdf)[0].raw_data().as_ref(), idat);
    assert_profile(&pdf);
}

fn assert_profile(pdf: &Pdf) {
    assert!(pdf.objects().into_iter().any(|object| {
        matches!(object, Object::Stream(stream)
            if stream.dict().get::<i32>("N") == Some(3)
                && stream.decoded_data().is_ok_and(|data| data.as_ref() == RGB_PROFILE))
    }));
}

#[test]
fn jpeg_reassembles_out_of_order_icc_segments_and_passes_through_the_dct_stream() {
    let source = common::fixture("images/photo.jpg");
    let (first, second) = RGB_PROFILE.split_at(RGB_PROFILE.len() / 2);
    let mut jpeg = source[..2].to_vec();
    for (index, bytes) in [(2, second), (1, first)] {
        jpeg.extend([0xff, 0xe2]);
        let length = u16::try_from(bytes.len() + 16).expect("short ICC chunk");
        jpeg.extend(length.to_be_bytes());
        jpeg.extend(b"ICC_PROFILE\0");
        jpeg.extend([index, 2]);
        jpeg.extend(bytes);
    }
    jpeg.extend(&source[2..]);
    let result = render(jpeg.clone());
    assert!(common::contains(&result.pdf, "/ICCBased"));
    let diagnostic = &result.image_diagnostics[0];
    assert_eq!(diagnostic.embedding, ImageEmbedding::JpegPassThrough);
    assert_eq!(diagnostic.embedded_bytes, jpeg.len());
    let pdf = Pdf::new(result.pdf).expect("parse PDF");
    assert_eq!(images(&pdf)[0].raw_data().as_ref(), jpeg);
    assert_profile(&pdf);
}

fn jpeg_marker(file: &mut Vec<u8>, marker: u8, payload: &[u8]) {
    file.extend([0xff, marker]);
    file.extend(
        u16::try_from(payload.len() + 2)
            .expect("short marker")
            .to_be_bytes(),
    );
    file.extend(payload);
}

/// A baseline JPEG whose single MCU has one zero block per component.
fn jpeg_sample(ids: &[u8], adobe: Option<u8>) -> Vec<u8> {
    let count = u8::try_from(ids.len()).expect("at most four components");
    let mut file = vec![0xff, 0xd8];
    if let Some(transform) = adobe {
        let mut app14 = *b"Adobe\0\x64\0\0\0\0\0";
        app14[11] = transform;
        jpeg_marker(&mut file, 0xee, &app14);
    }
    let mut quantization = [1; 65];
    quantization[0] = 0;
    jpeg_marker(&mut file, 0xdb, &quantization);
    // Both Huffman tables assign the bit 0 to symbol 0 (DC 0 or end of block).
    let mut huffman = [0; 36];
    huffman[1] = 1;
    huffman[18] = 0x10;
    huffman[19] = 1;
    jpeg_marker(&mut file, 0xc4, &huffman);
    let mut frame = vec![8, 0, 1, 0, 1, count];
    let mut scan = vec![count];
    for &id in ids {
        frame.extend([id, 0x11, 0]);
        scan.extend([id, 0]);
    }
    scan.extend([0, 63, 0]);
    jpeg_marker(&mut file, 0xc0, &frame);
    jpeg_marker(&mut file, 0xda, &scan);
    file.extend([
        ((1_u16 << (8 - 2 * count)) - 1).to_le_bytes()[0],
        0xff,
        0xd9,
    ]);
    file
}

#[test]
fn jpeg_keeps_gray_rgb_cmyk_and_ycck_compressed_with_the_right_pdf_parameters() {
    for (ids, adobe, color, inversion, explicit_rgb) in [
        (b"\x01".as_slice(), None, "/DeviceGray", false, false),
        (b"RGB".as_slice(), None, "/DeviceRGB", false, true),
        (b"RGB".as_slice(), Some(0), "/DeviceRGB", false, false),
        (b"CMYK".as_slice(), Some(0), "/DeviceCMYK", true, false),
        (
            b"\x01\x02\x03\x04".as_slice(),
            Some(2),
            "/DeviceCMYK",
            true,
            false,
        ),
    ] {
        let jpeg = jpeg_sample(ids, adobe);
        let result = render(jpeg.clone());
        assert!(common::contains(&result.pdf, color), "{ids:?} {adobe:?}");
        assert_eq!(
            common::contains(&result.pdf, "/Decode[1 0 1 0 1 0 1 0]"),
            inversion
        );
        assert_eq!(
            common::contains(&result.pdf, "/ColorTransform 0"),
            explicit_rgb
        );
        let pdf = Pdf::new(result.pdf).expect("parse PDF");
        assert_eq!(images(&pdf)[0].raw_data().as_ref(), jpeg);
    }
}

fn gif_data(image: &mut Vec<u8>, codes: &[(u32, u8)]) {
    let (mut value, mut bits) = (0_u32, 0);
    image.push(2); // LZW minimum code size
    for &(code, width) in codes {
        value |= code << bits;
        bits += width;
        if bits >= 8 {
            // One byte per sub-block, deliberately splitting codes.
            image.extend([1, value.to_le_bytes()[0]]);
            value >>= 8;
            bits -= 8;
        }
    }
    if bits > 0 {
        image.extend([1, value.to_le_bytes()[0]]);
    }
    image.extend([0, 0x3b]);
}

#[test]
fn gif_deinterlaces_an_offset_frame_with_a_local_palette_and_transparency() {
    let mut gif = b"GIF89a\x03\0\x05\0\x80\0\0".to_vec();
    gif.extend([0, 0, 0, 255, 255, 255]); // Global palette.
    gif.extend(b"\x21\xf9\x04\x01\0\0\x02\0");
    gif.extend(b"\x2c\x01\0\0\0\x01\0\x05\0\xc1"); // Local palette, interlaced.
    let palette = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]];
    gif.extend(palette.as_flattened());
    let codes = [
        (4, 3),
        (0, 3),
        (4, 3),
        (3, 3),
        (4, 3),
        (2, 3),
        (4, 3),
        (1, 3),
        (4, 3),
        (0, 3),
        (5, 3),
    ];
    gif_data(&mut gif, &codes);
    let mut color = [0; 45];
    for (row, index) in [(0, 0), (1, 1), (2, 2), (3, 0), (4, 3)] {
        let start = (row * 3 + 1) * 3;
        color[start..start + 3].copy_from_slice(&palette[index]);
    }
    let result = render(gif);
    let diagnostic = &result.image_diagnostics[0];
    assert_eq!((diagnostic.width_px, diagnostic.height_px), (3, 5));
    assert_samples(
        result,
        8,
        &color,
        &[0, 255, 0, 0, 255, 0, 0, 0, 0, 0, 255, 0, 0, 255, 0],
    );
}

#[test]
fn gif_grows_lzw_codes_and_handles_a_code_for_the_next_dictionary_entry() {
    let mut gif = b"GIF89a\x07\0\x01\0\x80\0\0".to_vec();
    let palette = [[16, 32, 48], [64, 80, 96]];
    gif.extend(palette.as_flattened());
    gif.extend(b"\x2c\0\0\0\0\x07\0\x01\0\0");
    gif_data(&mut gif, &[(4, 3), (0, 3), (1, 3), (6, 3), (8, 4), (5, 4)]);
    let pixels: Vec<u8> = [0, 1, 0, 1, 0, 1, 0]
        .into_iter()
        .flat_map(|index| palette[index])
        .collect();
    assert_samples(render(gif), 8, &pixels, &[]);
}

fn webp(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut image = b"RIFF\0\0\0\0WEBP".to_vec();
    for &(kind, data) in chunks {
        image.extend(kind);
        image.extend((data.len() as u32).to_le_bytes());
        image.extend(data);
        if data.len() % 2 != 0 {
            image.push(0);
        }
    }
    let size = (image.len() - 8) as u32;
    image[4..8].copy_from_slice(&size.to_le_bytes());
    image
}

fn vp8_after_alpha(image: &[u8]) -> &[u8] {
    assert_eq!(&image[30..34], b"ALPH");
    let alpha_size = u32::from_le_bytes(image[34..38].try_into().unwrap()) as usize;
    let chunk = 38 + alpha_size.next_multiple_of(2);
    assert_eq!(&image[chunk..chunk + 4], b"VP8 ");
    let payload_length =
        u32::from_le_bytes(image[chunk + 4..chunk + 8].try_into().unwrap()) as usize;
    &image[chunk + 8..][..payload_length]
}

#[test]
fn webp_vp8_color_and_both_alpha_encodings_match_reference_samples() {
    // A libwebp fixture with odd dimensions, several macroblocks, and compressed ALPH.
    let compressed = common::fixture("images/lossy-alpha.webp");
    assert_eq!(compressed[38] & 3, 1);

    // The same alpha ramp expressed as raw residuals with the gradient filter.
    // The first row predicts from the left. Later rows predict the exact ramp.
    let mut raw = vec![0; 1 + 65 * 33];
    raw[0] = 3 << 2;
    raw[2..66].fill(1);
    let uncompressed = webp(&[
        (b"VP8X", &compressed[20..30]),
        (b"ALPH", &raw),
        (b"VP8 ", vp8_after_alpha(&compressed)),
    ]);
    let alpha = (0_u8..65).collect::<Vec<_>>().repeat(33);
    for image in [compressed, uncompressed] {
        let rendered = render(image);
        let diagnostic = &rendered.image_diagnostics[0];
        assert_eq!((diagnostic.width_px, diagnostic.height_px), (65, 33));
        let color = samples(rendered, 8, &alpha);
        // FNV-1a of the RGB samples decoded by libwebp.
        let hash = color
            .into_iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
            });
        assert_eq!(hash, 0x9a19_f5b2_220d_2a81);
    }
}

#[test]
fn webp_vp8l_preserves_color_and_alpha() {
    let color: Vec<u8> = (0_u8..33)
        .flat_map(|y| (0_u8..65).flat_map(move |x| [x.wrapping_mul(y), x ^ y, x + y]))
        .collect();
    let alpha = (0_u8..65).collect::<Vec<_>>().repeat(33);
    assert_samples(
        render(common::fixture("images/lossless-alpha.webp")),
        8,
        &color,
        &alpha,
    );
}

#[test]
fn webp_animation_embeds_only_the_first_frame_at_its_canvas_offset() {
    let mut color = vec![0; 35 * 29 * 3];
    let mut alpha = vec![0; 35 * 29];
    for y in 2..22 {
        for x in 6..25 {
            let at = y * 35 + x;
            color[3 * at..3 * at + 3].copy_from_slice(&[61, 155, 223]);
            alpha[at] = 203;
        }
    }
    let rendered = render(common::fixture("images/animated.webp"));
    let diagnostic = &rendered.image_diagnostics[0];
    assert_eq!((diagnostic.width_px, diagnostic.height_px), (35, 29));
    assert_samples(rendered, 8, &color, &alpha);
}

#[test]
fn webp_keeps_an_icc_profile() {
    let original = common::fixture("images/lossless.webp");
    assert_eq!(&original[12..16], b"VP8L");
    let payload_length = u32::from_le_bytes(original[16..20].try_into().unwrap()) as usize;
    let extension = [0x20, 0, 0, 0, 23, 0, 0, 11, 0, 0];
    let result = render(webp(&[
        (b"VP8X", &extension),
        (b"ICCP", RGB_PROFILE),
        (b"VP8L", &original[20..20 + payload_length]),
    ]));
    assert!(common::contains(&result.pdf, "/ICCBased"));
    assert_profile(&Pdf::new(result.pdf).expect("parse PDF"));
}

#[test]
fn webp_rejects_truncated_entropy_data_after_a_valid_header() {
    let lossless = common::fixture("images/lossless.webp");
    let lossy = common::fixture("images/lossy-alpha.webp");
    for image in [
        webp(&[(b"VP8L", &lossless[20..25])]),
        webp(&[(b"VP8 ", &vp8_after_alpha(&lossy)[..10])]),
    ] {
        let error = common::render(
            r#"{"v":1,"pages":[{"children":[{"t":"image","asset":0}]}]}"#,
            vec![image],
        )
        .expect_err("truncated WebP");
        common::assert_error(&error, ErrorCode::UnsupportedImage, "pages[0].children[0]");
    }
}
