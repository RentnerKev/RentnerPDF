use std::hash::{BuildHasher, Hash};

use super::{FxBuildHasher, FxHashMap};

fn check<T: Hash + ?Sized>(value: &T) {
    assert_eq!(
        FxBuildHasher.hash_one(value),
        rustc_hash::FxBuildHasher.hash_one(value),
    );
}

fn xorshift(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn integers_match_rustc_hash() {
    for value in [
        0,
        1,
        100,
        u64::MAX,
        u64::MAX - 1,
        1 << 63,
        0x0123_4567_89ab_cdef,
    ] {
        check(&(value as u8));
        check(&(value as u16));
        check(&(value as u32));
        check(&value);
        check(&(value as usize));
        check(&(value as i8));
        check(&(value as i16));
        check(&(value as i32));
        check(&(value as i64));
        check(&u128::from(value));
        check(&(u128::from(value) << 64 | 7));
        check(&(i128::from(value as i64)));
    }
    let mut state = 0x9e37_79b9_7f4a_7c15;
    for _ in 0..4096 {
        let value = xorshift(&mut state);
        check(&value);
        check(&(value as u32));
        check(&(value as u16, (value >> 16) as u16));
        check(&(u128::from(value) << 64 | u128::from(value.rotate_left(17))));
    }
}

#[test]
fn byte_strings_of_every_length_match_rustc_hash() {
    let mut state = 0x2545_f491_4f6c_dd1d;
    let bytes: Vec<u8> = (0..200).map(|_| xorshift(&mut state) as u8).collect();
    for len in 0..=bytes.len() {
        check(&bytes[..len]);
        check(&bytes[bytes.len() - len..]);
    }
    for name in [
        "",
        "F1",
        "Type",
        "CharProcs",
        "a.sc",
        "uni00E4",
        "ExtGState",
    ] {
        check(name);
        check(&name.to_owned());
        check(&(name, 3_u32));
    }
}

#[test]
fn maps_iterate_in_the_order_of_rustc_hash() {
    let mut state = 0x1234_5678_9abc_def1;
    let keys: Vec<(u32, String)> = (0..2000)
        .map(|_| {
            let value = xorshift(&mut state);
            (value as u32, format!("glyph{}", value % 100_000))
        })
        .collect();

    let mut ours = FxHashMap::default();
    let mut reference = rustc_hash::FxHashMap::default();
    for (index, key) in keys.iter().enumerate() {
        ours.insert(key.clone(), index);
        reference.insert(key.clone(), index);
    }
    assert!(ours.iter().eq(reference.iter()));
}
