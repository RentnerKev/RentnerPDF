#![allow(clippy::expect_used, reason = "test code asserts invariants")]

use super::*;

// zlib-compressed "<svg>" with FTEXT, extra, name, comment and FHCRC.
const GZIP_OPEN_TAG: &[u8] =
    b"\x1f\x8b\x08\x1f\0\0\0\0\x02\xff\x05\0XY\x01\0\x07glyph.svg\0glyph member\0\
          \x22\x2d\xb3\x29\x2e\x4b\xb7\x03\0\xc1\x59\xd8\x60\x05\0\0\0";

const GZIP_EMPTY: &[u8] = b"\x1f\x8b\x08\0\0\0\0\0\x02\xff\x03\0\0\0\0\0\0\0\0\0";
const GZIP_CLOSE_TAG: &[u8] =
    b"\x1f\x8b\x08\0\0\0\0\0\x02\xff\xb3\xd1\x2f\x2e\x4b\xb7\x03\0\xfb\x25\xc0\x43\x06\0\0\0";

#[test]
fn glyphs_share_a_prepared_slice_with_distinct_colors_and_full_charges()
-> Result<(), Box<dyn std::error::Error>> {
    let markup = concat!(
        "<svg xmlns='http://www.w3.org/2000/sv&#103;'>",
        "<style>.café { fill: red }</style>",
        "<style><![CDATA[]]><![CDATA[.café { fill: /* comment */ currentColor !important }]]></style>",
        "<path id='glyph1' class='café' aria-label='' d='M0 0h8v8Z'/>",
        "<path id='gly&#112;h2' class='café' d='M10 10h8v8Z'/></svg>",
    )
    .as_bytes();
    let encoded = gzip::stored_fixture(markup);
    let charge = encoded.len() + markup.len();
    let initial_elements = 64;
    let pointers = encoded.as_ptr_range();
    let mut state = State {
        sources: std::iter::once(pointers.start.addr()..pointers.end.addr()).collect(),
        limits: Limits::default(),
        cancel: CancelToken::new(),
        bytes: 2 * charge,
        work: GlyphBudget {
            elements: initial_elements,
            pixels: 0,
        },
        prepared: HashMap::new(),
        cache_bytes: 0,
        error: None,
    };
    let fills = [(1, [1.0, 0.0, 0.0]), (2, [0.0, 0.0, 1.0])];
    for (id, color) in fills {
        let glyph = Glyph {
            id,
            em: (100.0, 100.0),
            color,
        };
        let drawing = state
            .convert(&encoded, glyph)
            .ok_or("missing glyph drawing")?;
        let fill = drawing.ops.iter().find_map(|op| match op {
            crate::display::VectorOp::Path(path) => path.fill.as_ref(),
            _ => None,
        });
        assert_eq!(
            fill.map(|fill| &fill.paint),
            Some(&crate::display::Paint::Color(color))
        );
        assert_eq!(state.prepared.len(), 1);
    }
    assert_eq!(state.bytes, 0);
    assert_eq!(state.work.elements, initial_elements - 2 * (5 + 2));
    Ok(())
}

#[test]
fn opentype_svg_bounds_encoded_and_decoded_bytes() {
    let markup = b"<svg xmlns='http://www.w3.org/2000/svg'><g id='glyph1'/></svg>";
    let cancel = CancelToken::new();
    let gzip = gzip::stored_fixture(markup);

    let mut remaining = gzip.len() + markup.len();
    assert_eq!(
        decode(&gzip, &mut remaining, &cancel)
            .expect("decode gzip")
            .as_ref(),
        markup
    );
    assert_eq!(remaining, 0);

    for (encoded, mut allowed) in [
        (markup.as_slice(), markup.len() - 1),
        (gzip.as_slice(), gzip.len() - 1),
        (gzip.as_slice(), gzip.len() + markup.len() - 1),
    ] {
        let error = decode(encoded, &mut allowed, &cancel).expect_err("byte limit");
        assert_eq!(error.code(), ErrorCode::LimitExceeded);
    }
    let mut remaining = gzip.len() + markup.len();
    let truncated = &gzip[..gzip.len() - 1];
    let error = decode(truncated, &mut remaining, &cancel).expect_err("truncated gzip");
    assert_eq!(error.code(), ErrorCode::UnsupportedImage);
}

#[test]
fn opentype_svg_decodes_concatenated_members_with_optional_headers() {
    let data = [GZIP_OPEN_TAG, GZIP_EMPTY, GZIP_CLOSE_TAG].concat();
    let markup = b"<svg></svg>";
    let mut budget = data.len() + markup.len();
    let decoded = decode(&data, &mut budget, &CancelToken::new()).expect("valid gzip members");
    assert_eq!(decoded.as_ref(), markup);
    assert_eq!(budget, 0);
}

#[test]
fn opentype_svg_charges_gzip_output_across_chunks() {
    let markup = vec![b'x'; 40 * 1024];
    let data = gzip::stored_fixture(&markup);
    let cancel = CancelToken::new();
    let mut budget = data.len() + markup.len();
    let decoded = decode(&data, &mut budget, &cancel).expect("gzip larger than one window");
    assert_eq!(decoded.as_ref(), markup);
    assert_eq!(budget, 0);

    let mut budget = data.len() + markup.len() - 1;
    let error = decode(&data, &mut budget, &cancel).expect_err("byte limit");
    assert_eq!(error.code(), ErrorCode::LimitExceeded);
}

#[test]
fn opentype_svg_rejects_invalid_gzip_framing() {
    let cancel = CancelToken::new();
    let invalid = |data: &[u8]| {
        let mut budget = data.len() + 16;
        let error = decode(data, &mut budget, &cancel).expect_err("invalid gzip framing");
        assert_eq!(error.code(), ErrorCode::UnsupportedImage);
    };
    let crc = GZIP_OPEN_TAG.len() - 8;
    let size = GZIP_OPEN_TAG.len() - 4;
    for (index, mask) in [(2, 1), (3, 0x20), (10, 0x80), (40, 1), (crc, 1), (size, 1)] {
        let mut data = GZIP_OPEN_TAG.to_vec();
        data[index] ^= mask;
        invalid(&data);
    }
    for len in 2..GZIP_OPEN_TAG.len() {
        invalid(&GZIP_OPEN_TAG[..len]);
    }
    invalid(&[GZIP_OPEN_TAG, GZIP_EMPTY, &[0]].concat());
}

#[test]
fn opentype_svg_preserves_the_gzip_text_field_limit() {
    let mut data = GZIP_EMPTY[..10].to_vec();
    data[3] = 0x10; // FCOMMENT
    data.extend(std::iter::repeat_n(b'a', usize::from(u16::MAX)));
    let end = data.len();
    data.push(0);
    data.extend_from_slice(&GZIP_EMPTY[10..]);
    let cancel = CancelToken::new();
    let mut budget = data.len();
    let decoded = decode(&data, &mut budget, &cancel).expect("comment at the limit");
    assert!(decoded.is_empty());
    assert_eq!(budget, 0);

    data.insert(end, b'a');
    let mut budget = data.len();
    let error = decode(&data, &mut budget, &cancel).expect_err("comment exceeds the limit");
    assert_eq!(error.code(), ErrorCode::UnsupportedImage);
}

#[test]
fn opentype_svg_honors_cancellation_before_charging_gzip() {
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut budget = GZIP_OPEN_TAG.len();
    let error = decode(GZIP_OPEN_TAG, &mut budget, &cancel).expect_err("cancelled render");
    assert_eq!(error.code(), ErrorCode::Aborted);
    assert_eq!(budget, GZIP_OPEN_TAG.len());
}
