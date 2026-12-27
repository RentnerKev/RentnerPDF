//! The numbers with a variable length in WOFF2 files.

use crate::fonts::sfnt::read::Cursor;

/// `UIntBase128`: seven bits per byte, the highest first, without leading
/// zeros and at most 32 bits.
pub(super) fn base_128(cursor: &mut Cursor<'_>) -> Option<u32> {
    let mut value = 0_u32;
    for index in 0..5 {
        let byte = cursor.read::<u8>()?;
        if index == 0 && byte == 0x80 {
            return None;
        }
        value = value.checked_mul(128)? | u32::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

/// `255UInt16`: one byte for small values.
pub(super) fn short(cursor: &mut Cursor<'_>) -> Option<u16> {
    const BYTE_VALUES: u16 = 253;
    match cursor.read::<u8>()? {
        253 => cursor.read(),
        254 => Some(BYTE_VALUES * 2 + u16::from(cursor.read::<u8>()?)),
        255 => Some(BYTE_VALUES + u16::from(cursor.read::<u8>()?)),
        value => Some(u16::from(value)),
    }
}

#[cfg(test)]
mod tests {
    use super::{Cursor, base_128, short};

    #[test]
    fn sizes_have_seven_bits_per_byte() {
        for (bytes, value) in [
            (&[0x3f][..], Some(63)),
            (&[0x81, 0x00], Some(128)),
            (&[0x8f, 0xff, 0xff, 0xff, 0x7f], Some(u32::MAX)),
            (&[0x90, 0x80, 0x80, 0x80, 0x00], None),
            (&[0x80, 0x01], None),
            (&[0x81, 0x80, 0x80, 0x80, 0x80, 0x00], None),
            (&[0x81], None),
        ] {
            assert_eq!(base_128(&mut Cursor::new(bytes)), value, "{bytes:x?}");
        }
    }

    #[test]
    fn small_values_take_one_byte() {
        for (bytes, value) in [
            (&[252][..], Some(252)),
            (&[255, 0], Some(253)),
            (&[255, 253], Some(506)),
            (&[254, 0], Some(506)),
            (&[254, 255], Some(761)),
            (&[253, 0x12, 0x34], Some(0x1234)),
            (&[253, 0x12], None),
        ] {
            assert_eq!(short(&mut Cursor::new(bytes)), value, "{bytes:?}");
        }
    }
}
