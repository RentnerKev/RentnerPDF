use super::encoder::ArithmeticEncoder;
use super::*;

// The test sequence for the arithmetic coder of T.88 Annex H.2: 256 bits coded with a
// single context.
const ENCODED: [u8; 30] = [
    0x84, 0xC7, 0x3B, 0xFC, 0xE1, 0xA1, 0x43, 0x04, 0x02, 0x20, 0x00, 0x00, 0x41, 0x0D, 0xBB, 0x86,
    0xF4, 0x31, 0x7F, 0xFF, 0x88, 0xFF, 0x37, 0x47, 0x1A, 0xDB, 0x6A, 0xDF, 0xFF, 0xAC,
];
const DECODED: [u8; 32] = [
    0x00, 0x02, 0x00, 0x51, 0x00, 0x00, 0x00, 0xC0, 0x03, 0x52, 0x87, 0x2A, 0xAA, 0xAA, 0xAA, 0xAA,
    0x82, 0xC0, 0x20, 0x00, 0xFC, 0xD7, 0x9E, 0xF6, 0xBF, 0x7F, 0xED, 0x90, 0x4F, 0x46, 0xA3, 0xBF,
];

// The encoder the JBIG2 tests use writes the bytes of the same sequence.
#[test]
fn the_test_encoder_writes_the_annex_h2_sequence() {
    let mut encoder = ArithmeticEncoder::new();
    let mut context = ArithmeticDecoderContext::default();
    for byte in DECODED {
        for bit in (0..8).rev() {
            encoder.encode(&mut context, byte >> bit & 1 != 0);
        }
    }
    assert_eq!(encoder.finish(), ENCODED);
}

#[test]
fn annex_h2_test_sequence() {
    let mut decoder = ArithmeticDecoder::new(&ENCODED);
    let mut context = ArithmeticDecoderContext::default();
    let mut decoded = [0_u8; 32];

    for byte in &mut decoded {
        for bit in (0..8).rev() {
            *byte |= (decoder.decode(&mut context) as u8) << bit;
        }
    }

    assert_eq!(decoded, DECODED);
    assert!(!decoder.is_exhausted());
}

#[test]
fn the_smallest_qe_decodes_many_decisions_per_marker() {
    let mut decoder = ArithmeticDecoder::new(&[]);
    let mut context = ArithmeticDecoderContext::default();
    context.reset_with_index(45);

    let mut decisions_per_marker = [0_u32; 3];
    for decisions in &mut decisions_per_marker {
        let markers = decoder.markers_seen;
        while decoder.markers_seen == markers {
            decoder.decode(&mut context);
            *decisions += 1;
        }
    }

    // The first marker comes from INITDEC, which leaves a single bit to read.
    assert!(
        decisions_per_marker[2] > 1 << 17,
        "{decisions_per_marker:?}"
    );
}

#[test]
fn counted_decisions_past_the_end_exhaust_the_decoder() {
    let mut decoder = ArithmeticDecoder::new(&[]);

    for _ in 0..1 << 10 {
        decoder.count_decisions(1 << 16);
    }
    assert!(!decoder.is_exhausted());

    decoder.count_decisions(1);
    assert!(decoder.is_exhausted());
}

#[test]
fn decisions_before_the_end_are_not_counted() {
    let mut decoder = ArithmeticDecoder::new(&[0x00; 4]);

    decoder.count_decisions(u32::MAX);
    decoder.count_decisions(u32::MAX);

    assert!(!decoder.is_exhausted());
}
