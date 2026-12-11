use std::hash::{Hash, Hasher};

use siphasher::sip128::{Hasher128, SipHasher13 as Reference};

use super::SipHasher13;

#[test]
fn matches_the_reference_vectors() {
    // Generated with cROUNDS=1, dROUNDS=3 and a 16-byte output.
    // https://github.com/veorq/SipHash/blob/32d067603b93b47828700880649198e0bfbbcffa/siphash.c
    let vectors = [
        (0, 0x0130_30dd_6adb_62fd_bea5_8827_b2bc_7ee7),
        (1, 0x63f0_2f2b_cc73_055e_a8ed_d360_0437_6ffc),
        (2, 0x95ea_6a8c_54c9_5b85_9b83_6905_097f_7875),
        (7, 0x77ab_4808_c82e_2fa6_c3e0_aaf2_23b9_8410),
        (8, 0x99c7_f935_ab16_4f72_b4da_e3d5_e1fe_12aa),
        (9, 0x427c_1394_000e_72f4_9439_f32c_04b8_dd81),
        (15, 0x0901_7e1e_eccd_2129_6c52_bdb2_0555_7ec1),
        (16, 0x9317_9e3d_f8b0_13b5_eb8e_5115_57d9_a8d0),
        (31, 0x1090_a7df_50e5_c317_8b85_3c5b_1c96_ea42),
        (32, 0xd317_740c_f360_3194_b257_78e6_de44_6c40),
        (63, 0xad60_52a7_0a6b_9f07_6f42_fe4e_e300_584c),
        (64, 0xc266_6aba_59a7_c84e_36a5_4a4b_f2de_5312),
        (127, 0x862f_861d_2f6f_2527_4f7a_4448_a0c3_463a),
        (255, 0xe93e_bbae_d065_a4f1_a558_210a_c1a4_28f5),
        (256, 0x7a70_9cb9_a27a_686a_5a02_0c3a_248b_6cf5),
        (257, 0xa746_6065_98b9_d88b_851a_57b1_6590_7413),
        (511, 0x164b_707d_91a3_67c0_200a_2fdf_5fb4_6e5c),
        (512, 0x3fe1_9448_146a_27d7_dc48_77e3_1d4e_a0c5),
    ];
    let message: [u8; 512] = std::array::from_fn(|index| index as u8);
    for (length, expected) in vectors {
        let mut hasher = SipHasher13::with_keys(0x0706_0504_0302_0100, 0x0f0e_0d0c_0b0a_0908);
        hasher.write(&message[..length]);
        let (low, high) = hasher.finish_words();
        let tag = u128::from(low) | (u128::from(high) << 64);
        assert_eq!(tag, expected, "{length} bytes");
    }
}

#[test]
fn all_partitions_through_two_words_match_the_reference() {
    let mut seed = 0xbd57_c5ad_c94a_18cb;
    let message: [u8; 16] = std::array::from_fn(|_| next(&mut seed) as u8);
    for length in 0..=message.len() {
        let input = &message[..length];
        let mut reference = Reference::new();
        reference.write(input);
        let expected = reference.finish128().as_u128();

        // Each bit chooses whether to end a write at that byte boundary.
        for boundaries in 0..(1_usize << length.saturating_sub(1)) {
            let mut actual = SipHasher13::new();
            let mut start = 0;
            for end in 1..length {
                if boundaries & (1 << (end - 1)) != 0 {
                    actual.write(&input[start..end]);
                    start = end;
                }
            }
            actual.write(&input[start..]);
            assert_eq!(
                actual.finish128(),
                expected,
                "{length} bytes, mask {boundaries}"
            );
        }
    }
}

#[test]
fn random_messages_match_at_every_split_and_across_repeated_writes() {
    let mut seed = 0x91f7_a36c_d024_bc65;
    for sample in 0..96 {
        let length = if sample < 32 {
            sample
        } else {
            (next(&mut seed) as usize) % 1025
        };
        let key0 = next(&mut seed);
        let key1 = next(&mut seed);
        let message: Vec<_> = (0..length).map(|_| next(&mut seed) as u8).collect();
        let mut reference = Reference::new_with_keys(key0, key1);
        reference.write(&message);
        let expected = reference.finish128().as_u128();

        for split in 0..=length {
            let mut actual = SipHasher13::with_keys(key0, key1);
            actual.write(&message[..split]);
            actual.write(&[]);
            actual.write(&message[split..]);
            assert_eq!(
                actual.finish128(),
                expected,
                "sample {sample}, split {split}"
            );
        }
        for width in 1..=17 {
            let mut actual = SipHasher13::with_keys(key0, key1);
            for chunk in message.chunks(width) {
                actual.write(chunk);
            }
            assert_eq!(
                actual.finish128(),
                expected,
                "sample {sample}, width {width}"
            );
        }
    }
}

#[test]
fn typed_hashes_and_writes_after_finish_match_the_reference() {
    fn write_values(hasher: &mut impl Hasher) {
        "font program".hash(hasher);
        (
            0xa5_u8,
            0x4321_u16,
            0x8765_4321_u32,
            0x1122_3344_5566_7788_u64,
        )
            .hash(hasher);
        (31_usize, -7_i8, -1234_i16, i32::MIN, i64::MIN).hash(hasher);
        (isize::MIN, u128::MAX, i128::MIN, &[0x71_u8, 0x23, 0xd4][..]).hash(hasher);
    }

    for pending in 0..8 {
        let mut actual = SipHasher13::new();
        let mut reference = Reference::new();
        let prefix = &[0xa9; 7][..pending];
        actual.write(prefix);
        reference.write(prefix);
        write_values(&mut actual);
        write_values(&mut reference);
        assert_eq!(actual.finish128(), reference.finish128().as_u128());
        assert_eq!(actual.finish(), reference.finish());

        actual.write(b"more data");
        reference.write(b"more data");
        assert_eq!(actual.finish128(), reference.finish128().as_u128());
        assert_eq!(actual.finish(), reference.finish());
    }
}

fn next(state: &mut u64) -> u64 {
    // A fixed xorshift sequence keeps both the keys and inputs reproducible.
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}
