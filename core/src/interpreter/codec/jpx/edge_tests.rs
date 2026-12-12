#![allow(clippy::expect_used)]
//! Edge cases and resource limits of the decoder, on hand-built codestreams.
//!
//! Several of them are deliberate deviations from upstream, which the differential tests in
//! `tests` account for; each test names what upstream does instead.

use super::test_codestream::{
    Builder, cdef, colr_enumerated, colr_icc, empty_packet, ihdr, jp2, packet, palette,
};
use super::{ColorSpace, DecoderContext, Image};

/// Data for a single cleanup pass, which makes some coefficients significant.
const DATA: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

#[derive(Debug, PartialEq)]
struct Decoded {
    color_space: ColorSpace,
    has_alpha: bool,
    /// The bit depth and the samples of each component.
    components: Vec<(u8, Vec<f32>)>,
}

fn decode(data: &[u8]) -> Result<Decoded, String> {
    let image = Image::new(data, None).map_err(|e| e.to_string())?;
    let mut context = DecoderContext::default();
    let decoded = image.decode(&mut context).map_err(|e| e.to_string())?;

    Ok(Decoded {
        color_space: image.color_space().clone(),
        has_alpha: image.has_alpha(),
        components: decoded
            .components()
            .iter()
            .map(|c| (c.bit_depth, c.samples().to_vec()))
            .collect(),
    })
}

#[test]
fn more_tiles_than_tile_parts_can_address_are_rejected() {
    let data = Builder::new(1000, 1000)
        .tile_size(1, 1)
        .tile_part(0, vec![], vec![])
        .build();
    assert_eq!(
        decode(&data).err().as_deref(),
        Some("image has more tiles than can be addressed")
    );

    let data = Builder::new(65535, 1)
        .tile_size(1, 1)
        .tile_part(0, vec![], vec![])
        .build();
    assert!(
        Image::new(&data, None).is_ok(),
        "65535 tiles are addressable"
    );
}

#[test]
fn images_beyond_the_memory_budget_are_rejected() {
    // Upstream allocates 40 GB of samples for this header.
    let data = Builder::new(100_000, 100_000).build();
    assert_eq!(
        decode(&data).err().as_deref(),
        Some("decoding needs too much memory")
    );
}

#[test]
fn code_block_structures_beyond_the_memory_budget_are_rejected() {
    // Two million 4 × 4 code-blocks in 32 layers: the samples fit, the layers do not.
    let data = Builder::new(8192, 4096)
        .code_block_exponent(2)
        .layers(32)
        .build();
    assert_eq!(
        decode(&data).err().as_deref(),
        Some("decoding needs too much memory")
    );
}

#[test]
fn coefficients_with_32_magnitude_bitplanes_are_rejected() {
    let image = |guard_bits| {
        Builder::new(8, 8)
            .guard_bits(guard_bits)
            .exponent(26)
            .tile_part(0, vec![], packet(&DATA))
            .build()
    };

    // 31 bitplanes fit next to the sign bit; upstream overwrites the sign with the 32nd.
    assert!(decode(&image(6)).is_ok());
    assert_eq!(
        decode(&image(7)).err().as_deref(),
        Some("code-block has more magnitude bitplanes than supported")
    );
}

#[test]
fn images_with_256_components_decode_all_of_them() {
    // Upstream counts components in eight bits and decodes no packet of such an image.
    let packets = (0..256).flat_map(|_| packet(&DATA)).collect::<Vec<_>>();
    let data = Builder::new(4, 4)
        .components(256)
        .tile_part(0, vec![], packets)
        .build();
    // On its own, an image of more than 255 colour channels is rejected.
    let image = Image::from_codestream(&data, 255, None).expect("parses");
    let mut context = DecoderContext::default();
    let decoded = image.decode(&mut context).expect("decodes");
    let components = decoded.components();

    let first = components[0].samples();
    assert!(first.iter().any(|sample| *sample != 128.0));
    assert_eq!(components[255].samples(), first);
}

#[test]
fn a_tile_cod_replaces_the_sop_and_eph_flags() {
    // EPH markers in the main header, none in the tile, whose packet has none.
    let eph = Builder::new(8, 8).coding_style(0x04);
    let cod = eph.cod(0, false, true);
    let overridden = decode(&eph.tile_part(0, cod, packet(&DATA)).build());

    let plain = decode(
        &Builder::new(8, 8)
            .tile_part(0, vec![], packet(&DATA))
            .build(),
    );
    let missing_eph = decode(
        &Builder::new(8, 8)
            .coding_style(0x04)
            .tile_part(0, vec![], packet(&DATA))
            .build(),
    );

    // Upstream keeps the EPH flag and drops the packet.
    assert_eq!(overridden, plain);
    assert_ne!(plain, missing_eph);
}

#[test]
fn tile_coding_markers_apply_in_the_order_of_precedence() {
    let builder = || Builder::new(8, 8).levels(1);
    let body = [packet(&DATA), empty_packet()].concat();
    let cod = builder().cod(0, false, true);
    let coc = builder().coc(0, false);
    let image = |header: Vec<u8>| decode(&builder().tile_part(0, header, body.clone()).build());

    // A tile COC wins over the tile COD wherever it is; upstream applies the later one.
    let coc_first = image([coc.clone(), cod.clone()].concat());
    let cod_first = image([cod.clone(), coc].concat());
    assert_eq!(coc_first, cod_first);
    assert_ne!(cod_first, image(cod), "the COC changes the wavelet");
}

#[test]
fn a_tile_cod_sets_the_wavelet_of_its_tile() {
    let body = [packet(&DATA), empty_packet()].concat();
    let irreversible = Builder::new(8, 8).levels(1).irreversible();
    let cod = irreversible.cod(0, false, true);
    let overridden = decode(&irreversible.tile_part(0, cod, body.clone()).build());

    let reversible = decode(
        &Builder::new(8, 8)
            .levels(1)
            .tile_part(0, vec![], body.clone())
            .build(),
    );
    let irreversible = decode(
        &Builder::new(8, 8)
            .levels(1)
            .irreversible()
            .tile_part(0, vec![], body)
            .build(),
    );

    // Upstream transforms with the wavelet of the main header.
    assert_eq!(overridden, reversible);
    assert_ne!(reversible, irreversible);
}

#[test]
fn the_multi_component_transform_follows_each_tile() {
    // Two 8 × 8 tiles side by side with three components each.
    let builder = || Builder::new(16, 8).tile_size(8, 8).components(3);
    let body = [
        packet(&DATA),
        packet(&[0x9A, 0xBC]),
        packet(&[0xDE, 0xF0, 0x11]),
    ]
    .concat();
    let image = |main_mct: bool, second_tile_header: Vec<u8>| {
        decode(
            &builder()
                .mct(main_mct)
                .tile_part(0, vec![], body.clone())
                .tile_part(1, second_tile_header, body.clone())
                .build(),
        )
        .expect("decodes")
    };
    let half = |decoded: &Decoded, right: bool| {
        decoded
            .components
            .iter()
            .flat_map(|(_, samples)| {
                samples
                    .iter()
                    .enumerate()
                    .filter(move |(index, _)| (index % 16 >= 8) == right)
                    .map(|(_, sample)| *sample)
            })
            .collect::<Vec<_>>()
    };

    let without = image(false, vec![]);
    let with = image(true, vec![]);
    // Only the second tile uses the transform; upstream applies the first tile's choice to
    // the whole image.
    let mixed = image(false, builder().cod(0, true, true));

    assert_ne!(half(&with, true), half(&without, true));
    assert_eq!(half(&mixed, false), half(&without, false));
    assert_eq!(half(&mixed, true), half(&with, true));
}

#[test]
fn incomplete_channel_definitions_are_ignored() {
    let codestream = Builder::new(4, 4)
        .components(2)
        .tile_part(0, vec![], [packet(&DATA), empty_packet()].concat())
        .build();
    let data = jp2(
        &codestream,
        &[ihdr(2, 8), colr_enumerated(17), cdef(&[(0, 1)])],
    );

    // Upstream keeps only the defined component, but still reports alpha.
    let decoded = decode(&data).expect("decodes");
    assert!(decoded.has_alpha);
    assert_eq!(decoded.components.len(), 2);
}

#[test]
fn opacity_goes_last_whatever_its_position_and_association() {
    let codestream = Builder::new(4, 4)
        .components(4)
        .tile_part(
            0,
            vec![],
            [
                packet(&DATA),
                packet(&[0x9A, 0xBC]),
                packet(&[0xDE, 0xF0, 0x11]),
                packet(&[0x22, 0x33, 0x44, 0x55, 0x66]),
            ]
            .concat(),
        )
        .build();
    let in_codestream_order =
        decode(&jp2(&codestream, &[ihdr(4, 8), colr_enumerated(16)])).expect("decodes");

    // Opacity for the red channel first, then red, green and blue. Upstream sorts it by its
    // association and takes blue for alpha.
    let data = jp2(
        &codestream,
        &[
            ihdr(4, 8),
            colr_enumerated(16),
            cdef(&[(1, 1), (0, 1), (0, 2), (0, 3)]),
        ],
    );
    let decoded = decode(&data).expect("decodes");

    let components = &in_codestream_order.components;
    assert!(decoded.has_alpha);
    assert_eq!(
        decoded.components,
        [
            components[1].clone(),
            components[2].clone(),
            components[3].clone(),
            components[0].clone(),
        ]
    );
}

#[test]
fn palette_images_need_a_single_component() {
    let [pclr, cmap] = palette(4, 3);
    let indices = jp2(
        &Builder::new(4, 4).build(),
        &[ihdr(1, 8), colr_enumerated(16), pclr.clone(), cmap.clone()],
    );
    let decoded = decode(&indices).expect("decodes");
    assert_eq!(decoded.color_space, ColorSpace::Gray);
    assert_eq!(decoded.components.len(), 1);

    // Upstream interleaves the second component with the indices of a gray image.
    let with_alpha = jp2(
        &Builder::new(4, 4).components(2).build(),
        &[ihdr(2, 8), colr_enumerated(16), pclr, cmap],
    );
    assert_eq!(
        decode(&with_alpha).err().as_deref(),
        Some("unsupported JP2 image")
    );
}

#[test]
fn chroma_of_another_precision_is_converted_at_its_own_precision() {
    // Luma in 8 bits and chroma in 9 bits, all at their neutral value. Upstream subtracts the
    // luma offset from the chroma, which gives a red tint.
    let codestream = Builder::new(4, 4).precisions(&[8, 9, 9]).build();
    let decoded = decode(&jp2(&codestream, &[ihdr(3, 8), colr_enumerated(18)])).expect("decodes");

    for (bit_depth, samples) in &decoded.components {
        assert_eq!(*bit_depth, 8);
        assert!(samples.iter().all(|sample| *sample == 128.0), "{samples:?}");
    }
}

#[test]
fn any_icc_profiles_give_the_number_of_channels() {
    // Upstream ignores `colr` method 3 and takes the four components for CMYK.
    let codestream = Builder::new(4, 4).components(4).build();
    let decoded = decode(&jp2(&codestream, &[ihdr(4, 8), colr_icc(3, b"RGB ")])).expect("decodes");

    assert_eq!(decoded.color_space, ColorSpace::Icc { num_channels: 3 });
    assert!(decoded.has_alpha);
}
