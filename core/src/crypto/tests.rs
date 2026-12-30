//! The published test vectors of the standards.
#![allow(clippy::expect_used, reason = "test code asserts invariants")]

use super::aes::Aes;
use super::keystream::Keystream;
use super::sha2::{sha256, sha512};

fn bytes(text: &str) -> Vec<u8> {
    let digits: Vec<u8> = text
        .chars()
        .filter_map(|digit| digit.to_digit(16))
        .map(|digit| digit as u8)
        .collect();
    digits
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| pair[0] << 4 | pair[1])
        .collect()
}

fn block(text: &str) -> [u8; 16] {
    bytes(text).try_into().expect("16 bytes")
}

/// The four blocks that every example of SP 800-38A encrypts.
const PLAIN: &str = "6bc1bee22e409f96e93d7e117393172a ae2d8a571e03ac9c9eb76fac45af8e51 \
     30c81c46a35ce411e5fbc1191a0a52ef f69f2445df4f9b17ad2b417be66c3710";
const KEY_128: &str = "2b7e151628aed2a6abf7158809cf4f3c";
const KEY_256: &str = "603deb1015ca71be2b73aef0857d7781 1f352c073b6108d72d9810a30914dff4";

#[test]
fn aes_matches_fips_197() {
    // Appendix C.1 and C.3.
    let plain = block("00112233445566778899aabbccddeeff");
    for (key, cipher) in [
        (
            "000102030405060708090a0b0c0d0e0f",
            "69c4e0d86a7b0430d8cdb78070b4c55a",
        ),
        (
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
            "8ea2b7ca516745bfeafc49904b496089",
        ),
    ] {
        let aes = Aes::new(&bytes(key)).expect("a key of 16 or 32 bytes");
        assert_eq!(aes.encrypt_block(plain), block(cipher));
        assert_eq!(aes.decrypt_block(block(cipher)), plain);
    }
    assert!(Aes::new(&[0; 24]).is_none());
}

#[test]
fn cbc_matches_sp_800_38a() {
    // F.2.1 and F.2.5.
    for (key, cipher) in [
        (
            KEY_128,
            "7649abac8119b246cee98e9b12e9197d 5086cb9b507219ee95db113a917678b2 \
             73bed6b8e3c1743b7116e69e22229516 3ff1caa1681fac09120eca307586e1a7",
        ),
        (
            KEY_256,
            "f58c4c04d6e5f1ba779eabfb5f7bfbd6 9cfc4e967edb808d679f777bc6702c7d \
             39f23369a9d9bacfa530e26304231461 b2eb05e2c39be9fcda6c19078c6a9d1b",
        ),
    ] {
        let iv = block("000102030405060708090a0b0c0d0e0f");
        let aes = Aes::new(&bytes(key)).expect("a key of 16 or 32 bytes");
        let mut data = bytes(PLAIN);
        aes.encrypt_cbc(&mut data, iv);
        assert_eq!(data, bytes(cipher));
        aes.decrypt_cbc(&mut data, iv);
        assert_eq!(data, bytes(PLAIN));
    }
}

#[test]
fn the_keystream_is_aes_in_counter_mode() {
    // Test cases 14 of the GCM specification: the key stream of a zero key
    // starts with the encrypted counter 0, then 1.
    let mut stream = Keystream::new(&[0; 32]);
    let first: [u8; 16] = stream.bytes();
    assert_eq!(first, block("dc95c078a2408989ad48a21492842087"));
    let aes = Aes::aes256(&[0; 32]);
    let next: [u8; 24] = stream.bytes();
    let mut counter = [0; 16];
    counter[15] = 1;
    assert_eq!(next[..16], aes.encrypt_block(counter));
    counter[15] = 2;
    assert_eq!(next[16..], aes.encrypt_block(counter)[..8]);
    counter[15] = 3;
    assert_eq!(stream.block(), aes.encrypt_block(counter));
}

#[test]
fn sha_2_matches_fips_180_4() {
    let long = b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu";
    assert_eq!(
        sha256(b"abc").to_vec(),
        bytes("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );
    assert_eq!(
        sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq").to_vec(),
        bytes("248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1")
    );
    assert_eq!(
        sha256(b"").to_vec(),
        bytes("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
    );
    assert_eq!(
        sha512(b"abc", true)[..48].to_vec(),
        bytes(
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed\
             8086072ba1e7cc2358baeca134c825a7"
        )
    );
    assert_eq!(
        sha512(long, true)[..48].to_vec(),
        bytes(
            "09330c33f71147e83d192fc782cd1b4753111b173b3b05d22fa08086e3b0f712\
             fcc7c71a557e2db966c3e9fa91746039"
        )
    );
    assert_eq!(
        sha512(b"abc", false).to_vec(),
        bytes(
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
             2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        )
    );
    assert_eq!(
        sha512(long, false).to_vec(),
        bytes(
            "8e959b75dae313da8cf4f72814fc143f8f7779c6eb9f7fa17299aeadb6889018\
             501d289e4900f7e4331b99dec4b5433ac7d329eeb6dd26545e96e55b874be909"
        )
    );
}
